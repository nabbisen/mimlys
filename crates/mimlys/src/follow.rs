//! Follow mode (REQ-CLI-003, REQ-CLI-005): drives a task's steps in this
//! process, prints events as they happen, prompts when the task waits for
//! the user, and turns stop signals into a pause (first) or a cancellation
//! (second), leaving within LIM-O1. At a prompt, where nothing runs, a stop
//! signal ends the wait for the user and the process leaves with the task
//! still waiting.

use crate::app::{App, AppError};
use crate::client::{Applied, Client};
use crate::messages;
use crate::output::Output;
use crate::prompt::{Decision, Interaction, PlanDecision, StopHandle};
use mimlys_core::api::{Answering, Reply, Request};
use mimlys_core::guard::Guarded;
use mimlys_core::ids::ActionId;
use mimlys_core::ids::{RequestId, SystemIds, TaskId};
use mimlys_core::limits::LIM_O1_STOP_MS;
use mimlys_core::runtime::RuntimeError;
use mimlys_core::runtime::{Reader, TaskView};
use mimlys_core::spi::PositionedEvent;
use mimlys_core::step::StepOutcome;
use mimlys_core::task::{TaskState, WaitKind};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Nothing requested, a pause requested, a cancellation requested.
const NONE: u8 = 0;
const PAUSE: u8 = 1;
const CANCEL: u8 = 2;

/// An action in flight that the first signal does not interrupt, or the
/// store's inability to say whether there is one.
#[derive(Clone, Debug, PartialEq, Eq)]
enum InFlight {
    /// The action and its effect, which tells the user why it is waited for.
    Action {
        tool: String,
        effect: mimlys_core::action::EffectKind,
    },
    /// The store could not say. Not being able to tell is not a reason to
    /// interrupt: the safe answer is that an action that cannot be undone may
    /// be in flight.
    Unknown,
}

impl InFlight {
    /// The waiting line for this action, in words for its effect.
    fn waiting_line(&self) -> String {
        match self {
            InFlight::Action { tool, effect } => messages::signal_waiting(tool, *effect),
            InFlight::Unknown => messages::signal_waiting_unknown(),
        }
    }

    /// What the second signal's line calls it.
    fn name(&self) -> String {
        match self {
            InFlight::Action { tool, .. } => tool.clone(),
            InFlight::Unknown => messages::SIGNAL_UNKNOWN_ACTION.to_owned(),
        }
    }
}

/// What the stop signals ask of the task's step in flight (REQ-CLI-005): the
/// runtime in the process, a fake in the unit tests.
trait Interrupt: Send + Sync {
    /// Asks the step to start no new action (the weakest request). The first
    /// signal makes it before it looks at what is in flight, so that an action
    /// that starts after the look is closed without starting and one that
    /// started before is seen by the look at the grace.
    ///
    /// The call never blocks. The step looks at the request again after it has
    /// recorded an action as running and before it makes the call (handoff
    /// 010f-4, external design §19.2), so that an action the look did not find
    /// is closed without a call: the look finds every action that was begun,
    /// and none makes its call after it.
    ///
    /// Returns which pause it is (external design §19.2; from 0.16): taken when the step in flight
    /// has finished, or applied now because none was in flight.
    fn start_no_new_action(&self) -> Pausing;
    /// Interrupts what can be undone: the model request, or an action whose
    /// rule after `unknown` (external design §7.2) is re-execution or rollback.
    fn interrupt(&self);
    /// As [`Interrupt::interrupt`], and whether a step was in flight to be interrupted: a request
    /// made between two steps interrupts nothing, and the step's end then says nothing of it.
    fn interrupt_in_flight(&self) -> bool {
        self.interrupt();
        true
    }
    /// Interrupts the step whatever it is doing. Returns the action that cannot
    /// be undone and was in flight, whose outcome is now unknown.
    fn interrupt_anyway(&self) -> Option<InFlight>;
    /// The action in flight that cannot be undone, if any.
    fn irreversible(&self) -> Option<InFlight>;
}

/// Which pause the runtime's answer to the first stop signal says it is (external design §19.2,
/// "The first signal's line says which pause it is"; from 0.16): the answer crosses the daemon's
/// wire as it is, so a served command and an embedded one say the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pausing {
    /// A step holds the task: the pause is noted (`Reply::Noted`) and taken when the step has
    /// finished. Also what is said when the answer is not one of the two, or is an error.
    AtBoundary,
    /// No step was in flight: the pause was applied (`Reply::Task`).
    Now,
    /// The task is over: the runtime refused because it has ended since the signal came, or it no
    /// longer knows the task (deleted meanwhile) (handoff 019c, items 7 and 8). There is no pause
    /// to say, and no cancel to say after a second signal: the task's own end is what the command
    /// reports.
    Over,
}

/// The pause that the runtime's answer to the first stop signal says it is: `Reply::Task`, the
/// pause was applied (no step was in flight); `Reply::Noted`, a step holds the task and takes it.
/// An answer that is neither, or an error (the task ended as the signal came), is the line that was
/// always said.
///
/// A refusal for a state (`RuntimeError::State`) when `task_ended` says the task is in a terminal
/// state, and a task the runtime does not know (deleted meanwhile), are [`Pausing::Over`]: the
/// pause the signal asked for will not come (handoff 019c, items 7 and 8). Any other refusal is
/// the line that was always said.
fn pausing_of(
    answer: Result<Reply, mimlys_core::runtime::RuntimeError>,
    task_ended: impl FnOnce() -> bool,
) -> Pausing {
    use mimlys_core::runtime::RuntimeError;
    match answer {
        Ok(Reply::Task(_)) => Pausing::Now,
        Ok(Reply::Noted(_)) => Pausing::AtBoundary,
        Err(RuntimeError::State(_)) if task_ended() => Pausing::Over,
        Err(e @ RuntimeError::NotFound { .. }) => {
            interrupted(Err(e));
            Pausing::Over
        }
        other => {
            interrupted(other.map(|_| ()));
            Pausing::AtBoundary
        }
    }
}

/// What a signal does with the runtime's answer to a request to interrupt. The runtime refuses a
/// task that is not known or has ended (external design §4): a signal that arrives as the task
/// ends has nothing left to interrupt, which is no failure of the command, and the task's own
/// end is what the command reports. A store that cannot be read is said in the log.
pub(crate) fn interrupted(result: Result<(), mimlys_core::runtime::RuntimeError>) {
    use mimlys_core::runtime::RuntimeError;
    match result {
        Ok(()) => {}
        Err(e @ (RuntimeError::State(_) | RuntimeError::NotFound { .. })) => {
            tracing::debug!("no step to interrupt: {e}");
        }
        Err(e) => tracing::warn!("a request to interrupt the step failed: {e}"),
    }
}

/// What the signals act on: the requests of the stop signals, sent through the client, and the
/// store's own record of what is in flight, read directly.
struct StepOf {
    runtime: Reader,
    client: Client,
    task_id: TaskId,
}

impl StepOf {
    fn send(&self, request: Request) -> Result<Reply, mimlys_core::runtime::RuntimeError> {
        self.client.send(request)
    }
}

impl Interrupt for StepOf {
    fn start_no_new_action(&self) -> Pausing {
        pausing_of(
            self.send(Request::StopAtBoundary {
                task_id: self.task_id,
            }),
            || {
                self.runtime
                    .get_task(self.task_id)
                    .is_ok_and(|view| view.task.state.is_terminal())
            },
        )
    }

    fn interrupt(&self) {
        self.interrupt_in_flight();
    }

    fn interrupt_in_flight(&self) -> bool {
        match self.send(Request::InterruptStep {
            task_id: self.task_id,
        }) {
            Ok(Reply::Interrupted { step_in_flight }) => step_in_flight,
            other => {
                interrupted(other.map(|_| ()));
                false
            }
        }
    }

    fn interrupt_anyway(&self) -> Option<InFlight> {
        let in_flight = self.irreversible();
        interrupted(
            self.send(Request::StopAnyway {
                task_id: self.task_id,
            })
            .map(|_| ()),
        );
        in_flight
    }

    fn irreversible(&self) -> Option<InFlight> {
        match self.runtime.irreversible_in_flight(self.task_id) {
            Ok(action) => action.map(|a| InFlight::Action {
                tool: a.tool,
                effect: a.effect,
            }),
            Err(_) => Some(InFlight::Unknown),
        }
    }
}

/// The stop-signal state shared with the signal task.
pub struct Signals {
    stage: AtomicU8,
    /// Whether the wait for an action that cannot be undone was said.
    waiting_said: AtomicBool,
    /// Whether the first signal found the task over (ended, or gone): no pause is coming, so a
    /// later signal says no cancel and sends nothing (handoff 019c, item 8).
    over: AtomicBool,
    /// Whether the watchdog interrupted the step at the grace: the step's end
    /// then says so, if it ended `cancelled` (never before).
    interrupted: AtomicBool,
    /// The lines said, for the unit tests; each was also written to standard error.
    /// Lock: recovered. A push.
    said: Mutex<Vec<String>>,
    /// Whether a prompt waits for the user (REQ-CLI-005).
    /// Lock: recovered. A three-valued state assigned whole (`Idle`, `Active`, `Stopped`); `stop_prompt` writes `Stopped` before it calls `stop()`, so a panic in that call leaves the state the process leaves on.
    prompt: Mutex<Prompt>,
    /// Ends the wait of the prompt, when the channel to the user has one that can be ended.
    stop: Option<StopHandle>,
    /// What the signals act on, once the task is known, and the signals that came before.
    /// Lock: ending. Several fields of one state machine changed in steps (`held += 1`, then a match on `request`).
    early: Mutex<Early>,
    /// What ends the command at a second signal while the request is in flight: the process
    /// (the unit tests put their own).
    leave: fn(&Leaving<'_>),
}

/// What a signal says, and what a second one does, while a command's request is in flight
/// (handoff 014e-6, 019b; external design §19.2).
pub struct InRequest {
    /// The first signal: what it waits for, and that a second leaves.
    pub first: String,
    /// The second signal: that the command leaves now, and what that leaves.
    pub leaving: String,
    /// Whether the command writes its error document to standard output (`--json`): the second
    /// signal then writes the `interrupted` document before the command leaves.
    pub json: bool,
}

impl InRequest {
    /// The request that creates the task (`run`, `task new`). `follows`: the command follows the
    /// task it creates, so that the first signal is the task's own (not `--detach`, not `--hold`).
    pub fn creation(app: &App, out: &Output, follows: bool) -> Self {
        Self {
            first: if follows {
                messages::SIGNAL_TASK_BEING_CREATED
            } else {
                messages::SIGNAL_REQUEST_BEING_HANDLED_ALONE
            }
            .to_owned(),
            leaving: messages::signal_leaving_creation(app.client.is_served()),
            json: out.json(),
        }
    }

    /// The request of another verb. `follows`: the command follows the task the request starts,
    /// so that the first signal is the task's own when it is started.
    pub fn other(app: &App, out: &Output, follows: bool) -> Self {
        Self {
            first: if follows {
                messages::SIGNAL_REQUEST_BEING_HANDLED
            } else {
                messages::SIGNAL_REQUEST_BEING_HANDLED_ALONE
            }
            .to_owned(),
            leaving: messages::signal_leaving_request(app.client.is_served()),
            json: out.json(),
        }
    }

    /// The request of a command that follows no task (`task cancel`, `promote`, `--detach`, ...).
    pub fn alone(app: &App, out: &Output) -> Self {
        Self::other(app, out, false)
    }

    /// The request of `grant` and `revoke`, which follow the task **whatever its state** unless
    /// they write JSON (handoff 019b-2, item 2). The signal that comes meanwhile is held, and the
    /// follower takes it as the task's own: the task pauses. For a task that is `running`, the
    /// request waits for the step in flight, and the line says so; for another it is the line of
    /// a request that starts the task. Under `--json` nothing is followed: the alone line.
    pub fn grant(app: &App, out: &Output, task_running: bool) -> Self {
        let mut said = Self::other(app, out, !out.json());
        said.first = grant_first_line(out.json(), task_running).to_owned();
        said
    }

    /// The deletions of `task prune`: the first signal says that the deletion in flight finishes
    /// and that no other task is deleted (handoff 019b-2, item 1).
    pub fn prune(app: &App, out: &Output) -> Self {
        let mut said = Self::alone(app, out);
        said.first = messages::SIGNAL_PRUNE_STOPS.to_owned();
        said
    }
}

/// The first signal's line of `grant` and `revoke` ([`InRequest::grant`]): without `--json` the
/// command follows the task, so the signal is the task's own and it pauses.
fn grant_first_line(json: bool, task_running: bool) -> &'static str {
    match (json, task_running) {
        (true, _) => messages::SIGNAL_REQUEST_BEING_HANDLED_ALONE,
        (false, true) => messages::SIGNAL_REQUEST_WAITS_THEN_PAUSES,
        (false, false) => messages::SIGNAL_REQUEST_BEING_HANDLED,
    }
}

/// What ends the command at a second signal: the request in flight, and the words that leave it.
pub struct Leaving<'a> {
    /// The id the request was sent under.
    pub request: RequestId,
    /// The leaving line, which is also the document's message.
    pub message: &'a str,
    /// Whether the command writes JSON ([`InRequest::json`]).
    pub json: bool,
}

/// The window a request is in flight in: what the signals say, and the id of the request.
struct Window {
    said: InRequest,
    id: RequestId,
}

/// What leaving needs, copied out of the window so that no lock is held while the command ends.
struct Left {
    request: RequestId,
    message: String,
    json: bool,
}

impl Left {
    fn of(window: &Window) -> Self {
        Self {
            request: window.id,
            message: window.said.leaving.clone(),
            json: window.said.json,
        }
    }
}

/// Where the signals stand before the task they are for is followed: the step they act on is
/// not known until [`Signals::bind`], and a signal that comes before is held.
#[derive(Default)]
struct Early {
    /// What the signals act on: set by `bind`.
    step: Option<Arc<dyn Interrupt>>,
    /// The signals that came before `bind`, each to be taken as it was the task's own.
    held: u32,
    /// The request, while it is in flight ([`Signals::requesting`]).
    request: Option<Window>,
}

/// Whether a prompt waits for the user, and whether a stop signal came to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Prompt {
    /// No prompt waits.
    Idle,
    /// A prompt waits for the user.
    Active,
    /// A stop signal came to the prompt: the process leaves.
    Stopped,
}

impl Signals {
    /// Listens for the stop signals, **before the request that starts the task is sent**
    /// (handoff 014e-5; REQ-CLI-005): since 014b the driver runs a task as soon as the request
    /// that makes it `running` is handled, and a signal that came before the follower listened
    /// met no handler, and the default ended the process with the task `running`.
    ///
    /// The listeners are made here, once, before the task that waits on them starts: a signal
    /// that arrives from now on is taken (the default action, which ends the process, no longer
    /// applies to it), and one that arrives while the first is being handled is not lost to a
    /// listener made after it. The task is not known yet: a signal that comes before
    /// [`Signals::bind`] is held, and **taken as the first stop signal of the task once it is
    /// bound** (and a second one as the second): the task pauses at its first boundary, and
    /// never runs on unasked.
    ///
    /// The first signal asks the step to start no new action and the task to pause and, when the
    /// step in flight cannot be interrupted without leaving an outcome unknown, says that it
    /// waits; the second interrupts anyway. A step that does not reach its end within LIM-O1 has
    /// what can be undone in it interrupted.
    ///
    /// A signal that comes while a prompt waits for the user (`begin_prompt`) ends that wait
    /// through `at_prompt` instead: nothing runs at a prompt, so there is nothing to pause or to
    /// cancel.
    ///
    /// `hangup`: the terminal's closing is a stop signal too (the process owns the task).
    pub fn listen(hangup: bool, at_prompt: Option<StopHandle>) -> Arc<Self> {
        let signals = Arc::new(Self::with_stop(at_prompt));
        let Ok(mut stop) = StopSignals::new(hangup) else {
            return signals;
        };
        let shared = Arc::clone(&signals);
        tokio::spawn(async move {
            while stop.recv().await.is_ok() {
                shared.arrived();
            }
        });
        signals
    }

    /// The signals of a command that does not follow: none is listened for.
    pub fn deaf() -> Arc<Self> {
        Arc::new(Self::with_stop(None))
    }

    /// The task is no longer followed: what the signals acted on (the store's handles it held) is
    /// let go. A command ends its process, which lets everything go; `mimlys demo` removes a store
    /// while it still runs, and Windows will not remove a database file that is open.
    pub fn release(&self) {
        self.early.ending().step = None;
    }

    /// The task exists and is followed: the signals act on it from now on, and those that came
    /// before are taken as its own, in order.
    pub fn bind(self: &Arc<Self>, runtime: Reader, client: Client, task_id: TaskId) {
        let step: Arc<dyn Interrupt> = Arc::new(StepOf {
            runtime,
            client,
            task_id,
        });
        self.bind_step(&step);
    }

    fn bind_step(self: &Arc<Self>, step: &Arc<dyn Interrupt>) {
        let held = {
            let mut early = self.early.ending();
            early.step = Some(Arc::clone(step));
            std::mem::take(&mut early.held)
        };
        for _ in 0..held {
            self.stopped(step, grace());
        }
    }

    /// One signal came: it acts on the step, or is held until there is one.
    ///
    /// **While a request is in flight** ([`Signals::requesting`]), the first signal is said at
    /// once, with what it waits for, and held; a second **ends the command at once**, as a second
    /// signal always does, so that LIM-O1 holds however long the request takes (handoff 014e-6;
    /// external design §19.2), after the error document of kind `interrupted` under `--json`
    /// (handoff 019b, item 2). Before the request is sent a signal is held, and said when the
    /// request is ([`Signals::requesting`], item 4); after it is answered it is held without a
    /// line, which takes no time worth one.
    fn arrived(self: &Arc<Self>) {
        enum Then {
            Act(Arc<dyn Interrupt>),
            Say(String),
            Leave(Left),
            Held,
        }
        let then = {
            let mut early = self.early.ending();
            match &early.step {
                Some(step) => Then::Act(Arc::clone(step)),
                None => {
                    early.held += 1;
                    match (&early.request, early.held) {
                        (Some(window), 1) => Then::Say(window.said.first.clone()),
                        (Some(window), _) => Then::Leave(Left::of(window)),
                        (None, _) => Then::Held,
                    }
                }
            }
        };
        match then {
            Then::Act(step) => self.stopped(&step, grace()),
            Then::Say(line) => self.say(line),
            Then::Held => {}
            Then::Leave(left) => self.leaves(&left),
        }
        // Last: the test seams wait for a signal to be dealt with, its line said included.
        SIGNALS_SEEN.fetch_add(1, Ordering::SeqCst);
    }

    /// The command leaves: the leaving line on standard error, then what ends the process.
    fn leaves(&self, left: &Left) {
        self.say(left.message.clone());
        (self.leave)(&Leaving {
            request: left.request,
            message: &left.message,
            json: left.json,
        });
    }

    /// Runs `request` with the signals knowing that it is in flight, **under the id the command
    /// made before it sent** (handoff 019b, items 1 and 3): `said` is what the first and the second
    /// signal say meanwhile ([`Signals::arrived`]), and `request` is given the id, which it sends
    /// the request under ([`crate::client::Client::under`]), so that the document a second signal
    /// writes names the request that the events carry. The id is never logged.
    ///
    /// The request is the only window a signal may end the command in: it is a call this process
    /// waits for and cannot cancel. **A signal that came before the window opens** is said as it
    /// opens, and is the first; the next one leaves (item 4).
    pub fn requesting<T>(&self, said: InRequest, request: impl FnOnce(RequestId) -> T) -> T {
        self.window(said, false, request)
            .expect("a window that does not stop is always opened")
    }

    /// As [`Signals::requesting`], for a command that sends one request after another and sends
    /// **none after the first stop signal** (`task prune`, handoff 019b-2, item 1): when a signal
    /// has come that no window has said (it came before this one), no request is sent and the
    /// answer is `None`, decided under the same lock that opens the window, so that a signal
    /// that comes between the command's check and its request is not missed. A signal that came
    /// while an earlier window was open was said then, as the first; it is **not said again**
    /// here. The second signal leaves, as in [`Signals::requesting`].
    pub fn requesting_unless_stopped<T>(
        &self,
        said: InRequest,
        request: impl FnOnce(RequestId) -> T,
    ) -> Option<T> {
        self.window(said, true, request)
    }

    /// The window of [`Signals::requesting`] and [`Signals::requesting_unless_stopped`]: `stops`
    /// is whether a signal that has come stops the request from being sent.
    fn window<T>(
        &self,
        said: InRequest,
        stops: bool,
        request: impl FnOnce(RequestId) -> T,
    ) -> Option<T> {
        /// Ends the window when the request returns, or unwinds.
        struct Done<'a>(&'a Signals);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.early.ending().request = None;
            }
        }
        hold_before_request();
        let id = RequestId::new(&SystemIds);
        let (first, left) = {
            let mut early = self.early.ending();
            let held = if early.step.is_none() { early.held } else { 0 };
            if stops && held >= 1 {
                return None;
            }
            let first = (held >= 1).then(|| said.first.clone());
            let window = Window { said, id };
            let left = (held >= 2).then(|| Left::of(&window));
            early.request = Some(window);
            (first, left)
        };
        let _done = Done(self);
        if let Some(line) = first {
            self.say(line);
        }
        if let Some(left) = left {
            self.leaves(&left);
        }
        Some(request(id))
    }

    /// How many signals came before the task was bound.
    #[cfg(test)]
    fn held(&self) -> u32 {
        self.early.ending().held
    }

    #[cfg(test)]
    fn new() -> Self {
        Self::with_stop(None)
    }

    fn with_stop(stop: Option<StopHandle>) -> Self {
        Self {
            stage: AtomicU8::new(NONE),
            waiting_said: AtomicBool::new(false),
            over: AtomicBool::new(false),
            interrupted: AtomicBool::new(false),
            said: Mutex::new(Vec::new()),
            prompt: Mutex::new(Prompt::Idle),
            stop,
            early: Mutex::default(),
            leave: leave_process,
        }
    }

    /// A prompt is about to wait for the user. False when it must not: a stop
    /// signal has already come (to an earlier prompt, or while the step that
    /// led here was running), and the process leaves instead of asking.
    pub fn begin_prompt(&self) -> bool {
        let mut prompt = self.prompt.recovered();
        if *prompt == Prompt::Stopped || self.stage() != NONE {
            *prompt = Prompt::Stopped;
            return false;
        }
        *prompt = Prompt::Active;
        true
    }

    /// The prompt has returned. True when a stop signal came to it: then
    /// whatever it returned is dropped, nothing is decided, and the process
    /// leaves with the task waiting.
    pub fn end_prompt(&self) -> bool {
        let mut prompt = self.prompt.recovered();
        if *prompt == Prompt::Stopped {
            return true;
        }
        *prompt = Prompt::Idle;
        false
    }

    /// A stop signal came. While a prompt waits it ends the wait and nothing
    /// else happens; true when it did. After the first one the process is
    /// leaving, and a further signal is taken the same way.
    fn stop_prompt(&self) -> bool {
        let mut prompt = self.prompt.recovered();
        match *prompt {
            Prompt::Idle => false,
            Prompt::Active => {
                *prompt = Prompt::Stopped;
                if let Some(stop) = &self.stop {
                    stop.stop();
                }
                true
            }
            Prompt::Stopped => true,
        }
    }

    /// Writes one line to standard error and keeps it.
    fn say(&self, line: String) {
        crate::output::diag(&line);
        self.said.recovered().push(line);
    }

    #[cfg(test)]
    fn lines(&self) -> Vec<String> {
        self.said.recovered().clone()
    }

    /// One stop signal arrived. The first asks the step to start no new action
    /// and the task to pause: if an action that cannot be undone is in flight,
    /// it says that it waits for it; the watchdog then interrupts what can be
    /// undone after `grace` if the pause has not been applied by then. The next
    /// ones interrupt at once, an action that cannot be undone included: its
    /// outcome is then unknown.
    fn stopped(self: &Arc<Self>, step: &Arc<dyn Interrupt>, grace: std::time::Duration) {
        if self.stop_prompt() {
            return;
        }
        match self.stage.load(Ordering::SeqCst) {
            NONE => {
                self.stage.store(PAUSE, Ordering::SeqCst);
                // The request first, the look after it. If the look finds no
                // action running, the request came before the step recorded its
                // action as running, and the step looks again after that record
                // and before its call: the action is closed without a call. If
                // the look finds it, it is waited for or interrupted by its
                // kind. No action falls between the two (A-33).
                let pausing = step.start_no_new_action();
                match step.irreversible() {
                    Some(in_flight) => {
                        self.say_waiting(&in_flight);
                    }
                    // The runtime's answer says which pause it is: taken when the step in flight
                    // has finished, or applied now because none was in flight (item 5).
                    None => match pausing {
                        Pausing::AtBoundary => self.say(messages::SIGNAL_PAUSING.to_owned()),
                        Pausing::Now => self.say(messages::SIGNAL_PAUSED_NOW.to_owned()),
                        // The task is over: no pause is coming, and nothing is said of one; a
                        // later signal says nothing either (the `_` arm).
                        Pausing::Over => {
                            self.over.store(true, Ordering::SeqCst);
                            return;
                        }
                    },
                }
                let step = Arc::clone(step);
                let shared = Arc::clone(self);
                tokio::spawn(async move {
                    tokio::time::sleep(grace).await;
                    if shared.stage() != PAUSE {
                        return;
                    }
                    match step.irreversible() {
                        Some(in_flight) => {
                            shared.say_waiting(&in_flight);
                        }
                        None => {
                            // Said by the step's end, once it has ended
                            // `cancelled` (`Signals::report_interruption`): not
                            // before, for the step may be between its model
                            // request and an action that cannot be undone.
                            shared.interrupted.store(true, Ordering::SeqCst);
                            if !step.interrupt_in_flight() {
                                // Nothing was in flight: the step's end has nothing to say.
                                shared.interrupted.store(false, Ordering::SeqCst);
                            }
                        }
                    }
                });
            }
            _ => {
                if self.over.load(Ordering::SeqCst) {
                    return;
                }
                self.stage.store(CANCEL, Ordering::SeqCst);
                match step.interrupt_anyway() {
                    Some(in_flight) => {
                        self.say(messages::signal_interrupting_anyway(&in_flight.name()))
                    }
                    None => self.say(messages::SIGNAL_CANCELLING.to_owned()),
                }
            }
        }
    }

    /// Says, once, that the process waits for an action that cannot be undone;
    /// whether this call said it.
    fn say_waiting(&self, in_flight: &InFlight) -> bool {
        let first = !self.waiting_said.swap(true, Ordering::SeqCst);
        if first {
            self.say(in_flight.waiting_line());
        }
        first
    }

    #[cfg(test)]
    fn waiting_said(&self) -> bool {
        self.waiting_said.load(Ordering::SeqCst)
    }

    /// A step is about to begin. The watchdog's interruption belongs to the step
    /// that was in flight when it was made: one made before this step began (the
    /// step ended by itself, with its action done, as the grace passed, and the
    /// request stayed for this step's boundary) interrupted nothing that this
    /// step or the one before it did, so it is forgotten and never said
    /// (external design §19.2: said once the step has ended so, never otherwise;
    /// handoff 010f, item 3).
    fn step_begins(&self) {
        self.interrupted.store(false, Ordering::SeqCst);
    }

    /// The step has ended `cancelled` and the pause is taken: if the watchdog
    /// interrupted it at the grace, says so, with the rollback only when the
    /// step wrote one. Said once.
    fn report_interruption(&self, rolled_back: bool) {
        if self.interrupted.swap(false, Ordering::SeqCst) {
            self.say(messages::signal_interrupted(grace().as_secs(), rolled_back));
        }
    }

    /// Whether the watchdog interrupted a step in flight and the step's end has not said so.
    fn is_interrupted(&self) -> bool {
        self.interrupted.load(Ordering::SeqCst)
    }

    fn stage(&self) -> u8 {
        self.stage.load(Ordering::SeqCst)
    }

    /// Marks the pause as applied so the watchdog stands down. A second
    /// signal that came meanwhile stays: the pause it found applied is not
    /// the answer to it.
    fn applied(&self) {
        let _ = self
            .stage
            .compare_exchange(PAUSE, NONE, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// A second stop signal while a request is in flight: the command leaves at once. The request is a
/// call this process waits for and cannot cancel, so the process ends; what it leaves is what a
/// killed command always left (external design §19.2; handoff 014e-6). **Under `--json` it first
/// writes the error document of kind `interrupted`** to standard output, flushed (handoff 019b,
/// item 2): its `detail.request` is the id of the request in flight, so that a script learns from
/// `events` whether the request took effect. The document carries the id only, never the request's
/// content. A standard output that is closed does not stop the exit (REQ-CLI-009).
fn leave_process(left: &Leaving<'_>) {
    if left.json {
        crate::output::error_document(&AppError::Interrupted {
            message: left.message.to_owned(),
            request: left.request.to_string(),
        });
    }
    std::process::exit(1);
}

/// The time a pause may take before the execution is cancelled: LIM-O1 less
/// one second, which leaves the second for the pause and the exit.
fn grace() -> std::time::Duration {
    let ms = u64::try_from(LIM_O1_STOP_MS)
        .unwrap_or(5000)
        .saturating_sub(1000);
    std::time::Duration::from_millis(ms)
}

/// The listeners for the stop signals, made once.
///
/// **The terminal's closing is a stop signal where the process owns the task** (REQ-CLI-005, from
/// 0.14): SIGHUP on Unix, and on Windows the console's close (`CTRL_CLOSE_EVENT`). A process that
/// follows a task a daemon owns (`hangup` false) leaves both unlistened: closing its terminal ends
/// it as it always did, and the task goes on in the daemon.
///
/// On Windows the system ends a process some seconds after its console is closed (about five,
/// which is LIM-O1) and lets its handler run meanwhile; this crate's runtime never returns from
/// the handler, so the process is ended by the system or by itself, whichever is first.
#[cfg(unix)]
pub(crate) struct StopSignals {
    interrupt: tokio::signal::unix::Signal,
    terminate: tokio::signal::unix::Signal,
    hangup: Option<tokio::signal::unix::Signal>,
}

#[cfg(unix)]
impl StopSignals {
    pub(crate) fn new(hangup: bool) -> std::io::Result<Self> {
        use tokio::signal::unix::{SignalKind, signal};
        Ok(Self {
            interrupt: signal(SignalKind::interrupt())?,
            terminate: signal(SignalKind::terminate())?,
            hangup: if hangup {
                Some(signal(SignalKind::hangup())?)
            } else {
                None
            },
        })
    }

    /// Waits for the next SIGINT, SIGTERM or (when listened for) SIGHUP; an error when none can
    /// come.
    pub(crate) async fn recv(&mut self) -> std::io::Result<()> {
        let hangup = async {
            match self.hangup.as_mut() {
                Some(hangup) => hangup.recv().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            r = self.interrupt.recv() => r.ok_or_else(closed),
            r = self.terminate.recv() => r.ok_or_else(closed),
            r = hangup => r.ok_or_else(closed),
        }
    }
}

fn closed() -> std::io::Error {
    std::io::Error::other("signal stream closed")
}

#[cfg(not(unix))]
pub(crate) struct StopSignals {
    interrupt: tokio::signal::windows::CtrlC,
    close: Option<tokio::signal::windows::CtrlClose>,
}

#[cfg(not(unix))]
impl StopSignals {
    pub(crate) fn new(hangup: bool) -> std::io::Result<Self> {
        Ok(Self {
            interrupt: tokio::signal::windows::ctrl_c()?,
            close: if hangup {
                Some(tokio::signal::windows::ctrl_close()?)
            } else {
                None
            },
        })
    }

    /// Waits for the next Ctrl-C or (when listened for) the console's close.
    pub(crate) async fn recv(&mut self) -> std::io::Result<()> {
        let close = async {
            match self.close.as_mut() {
                Some(close) => close.recv().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            r = self.interrupt.recv() => r.ok_or_else(closed),
            r = close => r.ok_or_else(closed),
        }
    }
}

/// The stop signals of a command that will follow a task, listened for **before the request that
/// starts the task is sent** (handoff 014e-5). A command that does not follow a task (`--detach`)
/// listens too, from 0.16, while its request is in flight (handoff 019b, item 3): the daemon goes
/// on with its task, and the signals are what [`Signals::requesting`] says.
pub fn listen(app: &App, interaction: &dyn Interaction) -> Arc<Signals> {
    Signals::listen(!app.client.is_served(), interaction.stop_handle())
}

/// The stop signals of a command that follows no task (`task cancel`, `promote`, a `--detach`
/// command's request, ...): listened for from here to the end of its request, which
/// [`Signals::requesting`] then bounds (handoff 019b, item 3). Made just before the request, so
/// that a signal at a prompt before it ends the command as it always did.
pub fn listen_alone(app: &App) -> Arc<Signals> {
    Signals::listen(!app.client.is_served(), None)
}

/// How many stop signals this process has dealt with (said, held, acted on): what the test seams
/// below wait for. A process runs one command, so the count is the command's.
static SIGNALS_SEEN: AtomicU32 = AtomicU32::new(0);

/// How long a test seam waits for its signals at most: a test that never sends them ends by itself.
const SEAM_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The test seams hold a command at a place its tests name, in a build with `debug_assertions` on
/// only (as `MIMLYS_RUN_DIR` is; nothing in a release build). Each writes the file the variable
/// names, and waits until stop signals have been dealt with, so that a test sends them where the
/// window is, and judges by state, not by a delay.
///
/// The test seam of handoff 014e-5: `MIMLYS_HOLD_BEFORE_FOLLOW=<file>` holds the command between
/// the request that started the task and the follower, until one signal has come. `grant` and
/// `revoke` hold at it too, right after their request (handoff 014e-6).
pub const HOLD_BEFORE_FOLLOW_ENV: &str = "MIMLYS_HOLD_BEFORE_FOLLOW";

/// The test seam of handoff 014e-6: `MIMLYS_HOLD_IN_REQUEST=<file>` holds **the request that
/// creates the task itself**, once the scope is copied and before the task is recorded (the place
/// a long copy takes the time), until `MIMLYS_HOLD_IN_REQUEST_SIGNALS` signals (default 1) have
/// come: a test sends the first, sees its line, and sends the second (which ends the command), or
/// lets the request go on after the first.
pub const HOLD_IN_REQUEST_ENV: &str = "MIMLYS_HOLD_IN_REQUEST";

/// How many signals [`HOLD_IN_REQUEST_ENV`] waits for.
pub const HOLD_IN_REQUEST_SIGNALS_ENV: &str = "MIMLYS_HOLD_IN_REQUEST_SIGNALS";

/// The seam: see [`HOLD_BEFORE_FOLLOW_ENV`].
pub async fn hold_before_follow() {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(marker) = std::env::var_os(HOLD_BEFORE_FOLLOW_ENV).filter(|v| !v.is_empty()) else {
        return;
    };
    let _ = std::fs::write(marker, b"held");
    let until = std::time::Instant::now() + SEAM_WAIT;
    while SIGNALS_SEEN.load(Ordering::SeqCst) == 0 && std::time::Instant::now() < until {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

/// The seam: see [`HOLD_IN_REQUEST_ENV`]. It blocks the thread of the request, as a long copy does.
pub fn hold_in_request() {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(marker) = std::env::var_os(HOLD_IN_REQUEST_ENV).filter(|v| !v.is_empty()) else {
        return;
    };
    let count = std::env::var(HOLD_IN_REQUEST_SIGNALS_ENV)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(1);
    let _ = std::fs::write(marker, b"held");
    let until = std::time::Instant::now() + SEAM_WAIT;
    while SIGNALS_SEEN.load(Ordering::SeqCst) < count && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// The seams of handoff 019b hold a command's request in the places its tests name, **in a build
/// with `debug_assertions` on only**: the code is not compiled in a release build, so that no
/// release build has the seam or reads its variables (`#[cfg(debug_assertions)]`, not a check at
/// run time).
///
/// `MIMLYS_HOLD_BEFORE_REQUEST=<file>` holds the command **before it opens its request's window**,
/// after it listens, until one signal has been dealt with (held, with no line: the window is not
/// open): the test of a signal just before the request (item 4). It writes the file when it holds.
pub const HOLD_BEFORE_REQUEST_ENV: &str = "MIMLYS_HOLD_BEFORE_REQUEST";

/// `MIMLYS_HOLD_REQUEST=<dir>` makes the process that **handles** requests (the command, embedded;
/// the daemon, served) hold one: when a request named `<name>` (`approve_action`, `cancel_task`,
/// ...) arrives and the file `<dir>/arm-<name>` exists, the process removes it (the first request
/// of that name is the one held), writes `<dir>/held-<name>`, and waits until `<dir>/release`
/// exists (60 s at most). The content of the arm file is `before` (the default: the request is
/// held before it is handled) or `after` (it is held after it took effect, before the answer is
/// given): the test says which. A request that is not armed is never held.
pub const HOLD_REQUEST_ENV: &str = "MIMLYS_HOLD_REQUEST";

/// The seam: see [`HOLD_BEFORE_REQUEST_ENV`].
#[cfg(debug_assertions)]
fn hold_before_request() {
    let Some(marker) = std::env::var_os(HOLD_BEFORE_REQUEST_ENV).filter(|v| !v.is_empty()) else {
        return;
    };
    let _ = std::fs::write(marker, b"held");
    let until = std::time::Instant::now() + SEAM_WAIT;
    while SIGNALS_SEEN.load(Ordering::SeqCst) == 0 && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(not(debug_assertions))]
fn hold_before_request() {}

/// Where in the handling of a request the seam [`HOLD_REQUEST_ENV`] holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldAt {
    /// Before the request is handled: nothing of it has taken effect.
    Before,
    /// After the request took effect, before its answer is given.
    After,
}

/// The seam: see [`HOLD_REQUEST_ENV`]. It blocks the thread that handles the request, as a long
/// request does.
#[cfg(debug_assertions)]
pub fn hold_request(name: &str, at: HeldAt) {
    let Some(dir) = std::env::var_os(HOLD_REQUEST_ENV)
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
    else {
        return;
    };
    let arm = dir.join(format!("arm-{name}"));
    let armed_at = match std::fs::read_to_string(&arm) {
        Ok(text) if text.trim() == "after" => HeldAt::After,
        Ok(_) => HeldAt::Before,
        Err(_) => return,
    };
    if armed_at != at || std::fs::remove_file(&arm).is_err() {
        return;
    }
    let _ = std::fs::write(dir.join(format!("held-{name}")), b"held");
    let until = std::time::Instant::now() + SEAM_WAIT;
    while !dir.join("release").exists() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(not(debug_assertions))]
pub fn hold_request(_name: &str, _at: HeldAt) {}

/// Follows the task until it waits for the user without an interactive channel, pauses, halts
/// or ends: prints its events, prompts when it waits, and sends what the user decides, and the
/// stop signals, as requests. **It never runs a step**: the driver does (external design §4, "The
/// driver and the follower"), and in embedded mode lives as long as the command.
///
/// The signals are listened for here: for a command that has sent no request that starts a task
/// first (the test loop's).
pub async fn drive(
    app: &App,
    task_id: TaskId,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<TaskView, AppError> {
    let signals = listen(app, interaction);
    drive_with(app, task_id, &signals, None, interaction, out).await
}

/// As [`drive`], with the signals the command listened for before it sent its request
/// ([`listen`]): those that came since are the task's own first, now it is known.
///
/// `from` is the position after which the events are printed: `None` for the position at the time
/// of the call (what this command's own request has not already made), and for a command that
/// makes its own task and must show every event of it (`mimlys demo`), the position
/// [`position_now`] gave before the request.
pub async fn drive_with(
    app: &App,
    task_id: TaskId,
    signals: &Arc<Signals>,
    from: Option<u64>,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<TaskView, AppError> {
    let runtime = app.reader.clone();
    let client = app.client.clone();
    signals.bind(runtime.clone(), client.clone(), task_id);
    let mut position = match from {
        Some(position) => position,
        None => last_position(&runtime, task_id)?,
    };
    // A task that is running is the driver's: it takes the task whoever made it so.
    client.attach(task_id);
    let mut rolled_back = false;
    // What the last decision was refused for (REQ-APR-007; external design §10.4): one line is
    // said for it, before anything else, when the task has been read again: that the request was
    // asked again or the plan replaced, when a card for it waits, and otherwise that the key
    // decided nothing because what it answered is no longer pending. Never who decided.
    let mut refusal_of_last: Option<Refused> = None;
    loop {
        let view = runtime.get_task(task_id)?;
        if let Some(refused) = refusal_of_last.take() {
            out.line(refusal_line(refused, &view));
        }
        let printed = print_new(&runtime, task_id, &mut position, interaction, out)?;
        if printed.step_started {
            // What the watchdog did before this step began did not touch it.
            signals.step_begins();
        }
        if signals.is_interrupted() {
            rolled_back |= printed.rolled_back;
        }
        match view.task.state {
            TaskState::Running => {
                // The pause the first signal asked for is requested once the step in flight has
                // ended: the watchdog stands down.
                if signals.stage() == PAUSE && view.task.pause_requested {
                    signals.applied();
                }
                client.changed().await;
                if let Some(error) = client.failure(task_id) {
                    return Err(error.into());
                }
                // The daemon of the task ended, and the store (read again now) still has the task
                // `running`: nobody runs it. A daemon that was stopped paused it first.
                if let Some(error) = client.daemon_ended_under(task_id)
                    && runtime.get_task(task_id)?.task.state == TaskState::Running
                {
                    return Err(error.into());
                }
            }
            TaskState::WaitingUser { wait_kind } => {
                if !interaction.interactive() {
                    // The plan is shown, so that what there is to decide is on the screen.
                    if wait_kind == WaitKind::Plan
                        && let Some(plan) = &view.plan
                    {
                        out.line(
                            crate::prompt::plan_text(&task_id.to_string(), plan)
                                .trim_end_matches('\n'),
                        );
                    }
                    out.line(messages::pending_non_interactive(
                        &task_id.to_string(),
                        wait_kind,
                    ));
                    return Ok(view);
                }
                match wait_kind {
                    WaitKind::Approval => {
                        let Some(approval) = view.pending_approval.clone() else {
                            return Ok(view);
                        };
                        let step_index = runtime
                            .persistence()
                            .load_actions(task_id)?
                            .iter()
                            .find(|a| a.action_id == approval.action_id)
                            .and_then(|a| {
                                runtime
                                    .persistence()
                                    .load_steps(task_id)
                                    .ok()?
                                    .iter()
                                    .find(|s| s.step_id == a.step_id)
                                    .map(|s| s.index)
                            });
                        if !signals.begin_prompt() {
                            return Ok(leave_at_prompt(signals, view, interaction));
                        }
                        let on_reject = app.on_reject_of(&view.task.profile);
                        let decision = interaction.approve(&approval, step_index, on_reject);
                        if signals.end_prompt() {
                            return Ok(leave_at_prompt(signals, view, interaction));
                        }
                        // The card's decision names the request it showed (REQ-APR-007).
                        let shown = Answering::approval(approval.approval_id);
                        match decision {
                            Decision::Approve => {
                                refusal_of_last = refusal(
                                    client.approve_action(task_id, None, shown),
                                    Refused::Request(approval.action_id),
                                )?;
                            }
                            Decision::Reject { note, halt } => {
                                refusal_of_last = refusal(
                                    client.reject_action(task_id, note, halt, shown),
                                    Refused::Request(approval.action_id),
                                )?;
                            }
                            Decision::Grant(kind) => {
                                // Sent once: it never took effect before. The task is read
                                // again either way.
                                if let Applied::Done(grant) =
                                    client.grant_capability(task_id, kind)?
                                {
                                    out.line(messages::grant_issued(
                                        &grant.grant_id.to_string(),
                                        &serde_json::to_string(grant.kind()).unwrap_or_default(),
                                    ));
                                }
                            }
                            Decision::Leave => return Ok(view),
                        }
                    }
                    WaitKind::Plan => {
                        let Some(plan) = view.plan.clone() else {
                            return Ok(view);
                        };
                        if !signals.begin_prompt() {
                            return Ok(leave_at_prompt(signals, view, interaction));
                        }
                        let on_reject = app.on_reject_of(&view.task.profile);
                        let decision = interaction.plan(&task_id.to_string(), &plan, on_reject);
                        if signals.end_prompt() {
                            return Ok(leave_at_prompt(signals, view, interaction));
                        }
                        // The plan's decision names the version it showed (REQ-APR-007).
                        let shown = Answering::plan(plan.version);
                        match decision {
                            PlanDecision::Approve { note } => {
                                refusal_of_last = refusal(
                                    client.approve_action(task_id, note, shown),
                                    Refused::Plan(plan.version),
                                )?;
                            }
                            PlanDecision::Reject { note, halt } => {
                                refusal_of_last = refusal(
                                    client.reject_action(task_id, note, halt, shown),
                                    Refused::Plan(plan.version),
                                )?;
                            }
                            PlanDecision::Cancel => {
                                client.cancel_task(task_id)?;
                            }
                            PlanDecision::Leave => return Ok(view),
                        }
                    }
                    WaitKind::Question => {
                        let Some(question) = view.pending_question.clone() else {
                            return Ok(view);
                        };
                        if !signals.begin_prompt() {
                            return Ok(leave_at_prompt(signals, view, interaction));
                        }
                        let answer = interaction.answer(&question);
                        if signals.end_prompt() {
                            return Ok(leave_at_prompt(signals, view, interaction));
                        }
                        match answer {
                            Some(text) => {
                                client.answer_question(task_id, &text)?;
                            }
                            None => return Ok(view),
                        }
                    }
                }
            }
            // A task that waits in the daemon's line is not running yet, and is followed all the
            // same: it starts when the one ahead leaves `running` (external design §19.5).
            TaskState::Created | TaskState::Paused | TaskState::Halted { .. }
                if client.queued(task_id).is_some() =>
            {
                client.changed().await;
                if let Some(error) = client.failure(task_id) {
                    return Err(error.into());
                }
            }
            _ => {
                // The step that was interrupted at the grace has ended `cancelled` and the pause
                // is taken: now it is true that the step was interrupted.
                if view.task.state == TaskState::Paused && last_step_cancelled(&runtime, task_id) {
                    signals.report_interruption(rolled_back);
                }
                return Ok(view);
            }
        }
    }
}

/// What a decision at a card was refused for: the task is read again, and one line says why the key
/// decided nothing ([`refusal_line`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refused {
    /// The request of this action.
    Request(ActionId),
    /// The plan of this version.
    Plan(u32),
}

/// The one line for a key that decided nothing, said once the task is read again (REQ-APR-007;
/// external design §10.4). **A card that waits for the same action** (a request asked again keeps
/// its action) **or a later version of the plan** says it was asked again or replaced. Anything
/// else (the other place decided it, the task goes on or has ended, another action waits) says that
/// the key decided nothing and that what it answered is no longer pending. It never says who
/// decided, nor how: the follower does not know, and the store records it.
fn refusal_line(refused: Refused, view: &TaskView) -> &'static str {
    match (refused, &view.task.state) {
        (
            Refused::Request(action),
            TaskState::WaitingUser {
                wait_kind: WaitKind::Approval,
            },
        ) if view
            .pending_approval
            .as_ref()
            .is_some_and(|a| a.action_id == action) =>
        {
            messages::REQUEST_ASKED_AGAIN
        }
        (
            Refused::Plan(shown),
            TaskState::WaitingUser {
                wait_kind: WaitKind::Plan,
            },
        ) if view.plan.as_ref().is_some_and(|p| p.version > shown) => messages::PLAN_REPLACED,
        (Refused::Request(_), _) => messages::KEY_REQUEST_NO_LONGER_PENDING,
        (Refused::Plan(_), _) => messages::KEY_PLAN_NO_LONGER_PENDING,
    }
}

/// The answer to a decision that named what it answered (REQ-APR-007; external design §10.4):
/// `Some(refused)` when what it named was no longer pending, so that nothing was decided and the
/// task is read again; any other error is the command's, as it always was.
fn refusal(
    answer: Result<mimlys_core::task::Task, RuntimeError>,
    refused: Refused,
) -> Result<Option<Refused>, AppError> {
    match answer {
        Ok(_) => Ok(None),
        Err(RuntimeError::NotPending { .. }) => Ok(Some(refused)),
        Err(other) => Err(other.into()),
    }
}

/// Whether the task's last step ended `cancelled`.
fn last_step_cancelled(runtime: &Reader, task_id: TaskId) -> bool {
    runtime
        .persistence()
        .load_steps(task_id)
        .ok()
        .and_then(|steps| steps.last().and_then(|s| s.outcome))
        == Some(StepOutcome::Cancelled)
}

/// A stop signal came to a prompt, or before it: the task stays as it is,
/// waiting, and the one line says so and how to go on (REQ-CLI-005). The
/// process then leaves with success.
fn leave_at_prompt(signals: &Signals, view: TaskView, interaction: &dyn Interaction) -> TaskView {
    // The demo's task goes with the demo's directory: no line tells the person to decide it later.
    if interaction.says_stop_at_prompt()
        && let TaskState::WaitingUser { wait_kind } = view.task.state
    {
        signals.say(messages::signal_at_prompt(
            &view.task.task_id.to_string(),
            wait_kind,
        ));
    }
    view
}

/// The position of the last event of the store now, whichever task it belongs to: the events a
/// request makes come after it.
pub fn position_now(app: &App) -> Result<u64, AppError> {
    let mut position = 0;
    loop {
        let batch = app.reader.get_events(None, position, 1000)?;
        match batch.last() {
            Some(last) => position = last.position,
            None => return Ok(position),
        }
    }
}

fn last_position(runtime: &Reader, task_id: TaskId) -> Result<u64, AppError> {
    let mut position = 0;
    loop {
        let batch = runtime.get_events(Some(task_id), position, 1000)?;
        match batch.last() {
            Some(last) => position = last.position,
            None => return Ok(position),
        }
    }
}

/// What `print_new` found among the events it printed.
#[derive(Clone, Copy, Debug, Default)]
struct Printed {
    /// A `workspace.rollback` was among them: the step's workspace changes
    /// were rolled back.
    rolled_back: bool,
    /// A `step.started` was among them: a step began.
    step_started: bool,
}

fn print_new(
    runtime: &Reader,
    task_id: TaskId,
    position: &mut u64,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<Printed, AppError> {
    let mut printed = Printed::default();
    loop {
        let batch = runtime.get_events(Some(task_id), *position, 1000)?;
        if batch.is_empty() {
            return Ok(printed);
        }
        for e in &batch {
            let name = match &e.record {
                mimlys_core::newer::Read::Known(record) => record.event.name().to_owned(),
                mimlys_core::newer::Read::Newer(newer) => {
                    newer.text("event").unwrap_or_default().to_owned()
                }
            };
            printed.rolled_back |= name == "workspace.rollback";
            printed.step_started |= name == "step.started";
            interaction.before_event(&name, out);
            out.line(event_text_read(e));
            // The notice of a model change, said from the event (REQ-MDL-010; RFC 019 decision 4):
            // by every command that follows the task, in the start's words, once per command,
            // whichever of the start and the event meets it first. `events` shows the line only.
            say_model_change(&e.record);
            *position = e.position;
        }
    }
}

/// The notice of a model change, when `record` is the event `task.model_changed`: said once per
/// command, in the start's words. Whether this call said it.
fn say_model_change(record: &mimlys_core::newer::Read<mimlys_core::event::EventRecord>) -> bool {
    if let mimlys_core::newer::Read::Known(record) = record
        && let mimlys_core::event::Event::TaskModelChanged { backend, was, now } = &record.event
    {
        return crate::output::model_changed_notice(backend, was, now);
    }
    false
}

/// One event as a human line: time, name, and the payload as `key=value`.
pub fn event_text(e: &PositionedEvent) -> String {
    let at = e.record.at.to_rfc3339();
    let time = at.get(11..19).unwrap_or(&at).to_owned();
    let value = serde_json::to_value(&e.record.event).unwrap_or_default();
    let detail = match value.as_object() {
        Some(map) => map
            .iter()
            .filter(|(k, _)| k.as_str() != "event")
            .map(|(k, v)| match v {
                serde_json::Value::String(s) => format!("{k}={s}"),
                other => format!("{k}={other}"),
            })
            .collect::<Vec<_>>()
            .join(" "),
        None => String::new(),
    };
    messages::event_line(&time, e.record.event.name(), &detail)
}

/// One event as a reader meets it: the line of [`event_text`] for an event this release reads,
/// and for one a newer release wrote (REQ-MAIN-006), its name and its fields as written, each
/// word this release does not know followed by the marker.
pub fn event_text_read(e: &mimlys_core::spi::PositionedRead) -> String {
    use mimlys_core::newer::Read;
    let newer = match &e.record {
        Read::Known(record) => {
            return event_text(&PositionedEvent {
                position: e.position,
                record: record.clone(),
            });
        }
        Read::Newer(newer) => newer,
    };
    let at = newer.text("at").unwrap_or_default();
    let time = at.get(11..19).unwrap_or(at).to_owned();
    let name = messages::marked(
        newer.text("event").unwrap_or_default(),
        newer.is_unknown("event"),
    );
    let detail = newer
        .raw
        .as_object()
        .map(|map| {
            map.iter()
                .filter(|(k, _)| {
                    k.as_str() != "event"
                        && !mimlys_core::event::ENVELOPE_FIELDS.contains(&k.as_str())
                })
                .map(|(k, v)| {
                    let shown = match v {
                        serde_json::Value::String(s) => format!("{k}={s}"),
                        other => format!("{k}={other}"),
                    };
                    messages::marked(&shown, newer.is_unknown_in(k))
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    messages::event_line(&time, &name, &detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mimlys_core::action::EffectKind;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;

    /// A step that counts what was asked of it, and in which order. `in_flight`
    /// is the action that cannot be undone, when one is running.
    #[derive(Default)]
    struct Fake {
        undoable: AtomicUsize,
        anyway: AtomicUsize,
        no_new_action: AtomicUsize,
        /// The pause the runtime's answer to the first signal says it is.
        pausing: Mutex<Option<Pausing>>,
        in_flight: Mutex<Option<InFlight>>,
        /// `start_no_new_action` and `irreversible`, in the order they were called.
        order: Mutex<Vec<&'static str>>,
    }

    impl Fake {
        fn running(&self, tool: Option<&str>) {
            *self.in_flight.lock().unwrap() = tool.map(|tool| InFlight::Action {
                tool: tool.to_owned(),
                effect: EffectKind::ExternalWrite,
            });
        }

        fn interrupted(&self) -> usize {
            self.undoable.load(Ordering::SeqCst)
        }

        fn interrupted_anyway(&self) -> usize {
            self.anyway.load(Ordering::SeqCst)
        }

        fn asked_no_new_action(&self) -> usize {
            self.no_new_action.load(Ordering::SeqCst)
        }
    }

    impl Interrupt for Fake {
        fn start_no_new_action(&self) -> Pausing {
            self.no_new_action.fetch_add(1, Ordering::SeqCst);
            self.order.lock().unwrap().push("start_no_new_action");
            self.pausing.lock().unwrap().unwrap_or(Pausing::AtBoundary)
        }

        fn interrupt(&self) {
            self.undoable.fetch_add(1, Ordering::SeqCst);
        }

        fn interrupt_anyway(&self) -> Option<InFlight> {
            self.anyway.fetch_add(1, Ordering::SeqCst);
            self.in_flight.lock().unwrap().clone()
        }

        fn irreversible(&self) -> Option<InFlight> {
            self.order.lock().unwrap().push("irreversible");
            self.in_flight.lock().unwrap().clone()
        }
    }

    fn step() -> (Arc<Fake>, Arc<dyn Interrupt>) {
        let fake = Arc::new(Fake::default());
        let step: Arc<dyn Interrupt> = fake.clone();
        (fake, step)
    }

    /// Lets the watchdog task run after the clock moved.
    async fn settle() {
        for _ in 0..5 {
            tokio::task::yield_now().await;
        }
    }

    /// The waiting line for `rypsok.send`, an external write.
    fn waiting() -> String {
        messages::signal_waiting("rypsok.send", EffectKind::ExternalWrite)
    }

    /// Whether any line said speaks of an interruption of the step.
    fn said_interrupted(signals: &Signals) -> bool {
        signals
            .lines()
            .iter()
            .any(|l| l.contains("so it was interrupted"))
    }

    /// REQ-ARCH-004, external design §4 ("The driver and the follower"): the follower runs no
    /// step and calls no verb of the runtime: it reads the task and its events, prompts, and
    /// sends requests. The text of this file, before its tests, names none of the methods that
    /// run a step or write to a task.
    #[test]
    fn req_arch_004_the_follower_runs_no_step_and_calls_no_verb() {
        let source = include_str!("follow.rs");
        let code = source
            .split("#[cfg(test)]\nmod tests")
            .next()
            .expect("the file has a first part");
        let code: String = code
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for forbidden in [
            ".run_step(",
            ".run_until_wait(",
            "runtime.cancel_task",
            "runtime.pause_task",
            "runtime.approve_action",
            "runtime.reject_action",
            "runtime.answer_question",
            "runtime.grant_capability",
            "runtime.start_no_new_action",
            "runtime.interrupt_step",
        ] {
            assert!(!code.contains(forbidden), "the follower calls {forbidden}");
        }
    }

    /// REQ-APR-007: of the answers to a decision that named what it answered, only the refusal for
    /// what is no longer pending is a refusal that reads the task again; a decision that took effect
    /// is none, and every other error is the command's own, as it always was (`[g]` never reaches
    /// this: a grant names nothing).
    ///
    /// Mutation: every error of a decision is taken for a refusal.
    #[test]
    fn req_apr_007_only_a_decision_for_what_is_not_pending_is_read_again() {
        use mimlys_core::task::StateError;
        let action = ActionId::from_uuid(uuid::Uuid::from_u128(1));
        let refused = RuntimeError::NotPending {
            named: "approval x".into(),
            state: "waiting_user".into(),
            pending: None,
            approval_id: None,
            plan_version: None,
        };
        assert_eq!(
            refusal(Err(refused), Refused::Request(action)).unwrap(),
            Some(Refused::Request(action))
        );
        let other = RuntimeError::State(StateError::Illegal {
            from: "running".into(),
            input: "approve_action".into(),
        });
        assert!(refusal(Err(other), Refused::Plan(1)).is_err());
        let invalid = RuntimeError::InvalidRequest {
            detail: "`plan_version` names a plan".into(),
        };
        assert!(refusal(Err(invalid), Refused::Plan(1)).is_err());
    }

    /// REQ-CLI-005, LIM-O1: the grace is LIM-O1 less one second.
    #[test]
    fn req_cli_005_the_grace_is_lim_o1_less_one_second() {
        assert_eq!(
            grace(),
            std::time::Duration::from_millis(u64::try_from(LIM_O1_STOP_MS).unwrap() - 1000)
        );
    }

    /// REQ-CLI-005: one signal asks for a pause and interrupts nothing while the
    /// grace runs; a pause applied within it stands the watchdog down for good.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_a_pause_applied_in_time_stands_the_watchdog_down() {
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        signals.stopped(&step, grace());
        settle().await; // the watchdog starts its sleep
        assert_eq!(signals.stage(), PAUSE);
        tokio::time::advance(grace() - std::time::Duration::from_millis(1)).await;
        settle().await;
        assert_eq!(fake.interrupted(), 0, "within the grace");
        signals.applied();
        assert_eq!(signals.stage(), NONE);
        tokio::time::advance(grace() * 3).await;
        settle().await;
        assert_eq!(fake.interrupted(), 0, "the pause was applied");
        assert_eq!(fake.interrupted_anyway(), 0);
        assert!(!said_interrupted(&signals));
    }

    /// REQ-CLI-005, LIM-O1: a pause not applied within the grace has what can be
    /// undone interrupted, once, and only then; nothing is interrupted anyway.
    /// The watchdog does not say so: the step's end does, once the step has ended
    /// `cancelled` (`report_interruption`).
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_a_pause_not_applied_in_time_interrupts_what_can_be_undone() {
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        signals.stopped(&step, grace());
        settle().await; // the watchdog starts its sleep
        tokio::time::advance(grace() - std::time::Duration::from_millis(1)).await;
        settle().await;
        assert_eq!(fake.interrupted(), 0, "not before the grace");
        tokio::time::advance(std::time::Duration::from_millis(50)).await;
        settle().await;
        assert_eq!(fake.interrupted(), 1, "at the grace");
        assert_eq!(fake.interrupted_anyway(), 0);
        assert_eq!(signals.stage(), PAUSE, "the pause still stands");
        assert!(!signals.waiting_said(), "nothing was waited for");
        assert!(
            !said_interrupted(&signals),
            "the interruption is not said at the grace: {:?}",
            signals.lines()
        );
        // The step now reaches an action that cannot be undone, as it could
        // before the request was read at the start of an execution: the runtime
        // closes such an action without starting it, so there is nothing to
        // wait for, and nothing looks again (no re-check loop): no line is said,
        // neither a wait nor an interruption, until the step's end reports.
        fake.running(Some("rypsok.send"));
        tokio::time::advance(grace() * 3).await;
        settle().await;
        assert!(!signals.waiting_said());
        assert_eq!(signals.lines(), [messages::SIGNAL_PAUSING]);
        assert_eq!(fake.interrupted(), 1, "interrupted once, at the grace");
    }

    /// REQ-CLI-005, handoff 014e-5: a signal that comes before the task is bound (the request that
    /// starts it is being sent) acts on nothing, is held, and is taken as the task's first stop
    /// signal when it is bound: the step is asked for no new action, and nothing is interrupted.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_a_signal_before_the_task_is_known_is_its_first_signal() {
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        signals.arrived();
        assert_eq!(signals.held(), 1, "held, not lost");
        assert_eq!(fake.asked_no_new_action(), 0, "nothing to act on yet");
        assert_eq!(signals.stage(), NONE);
        signals.bind_step(&step);
        assert_eq!(signals.held(), 0);
        assert_eq!(
            fake.asked_no_new_action(),
            1,
            "the first signal of the task"
        );
        assert_eq!(signals.stage(), PAUSE);
        assert_eq!(
            fake.interrupted_anyway(),
            0,
            "a first signal cancels nothing"
        );
        // One that comes after the task is bound is the second.
        signals.arrived();
        assert_eq!(
            fake.interrupted_anyway(),
            1,
            "the second signal of the task"
        );
    }

    /// The signals of a unit test: the command's leaving is counted in `left`, not made.
    fn signals_that_leave_into(leave: fn(&Leaving<'_>)) -> Arc<Signals> {
        let mut signals = Signals::new();
        signals.leave = leave;
        Arc::new(signals)
    }

    fn in_request() -> InRequest {
        InRequest {
            first: "first".to_owned(),
            leaving: "leaving".to_owned(),
            json: false,
        }
    }

    /// REQ-CLI-005, LIM-O1, handoff 014e-6, external design §19.2: **while the request that
    /// starts the task is in flight**, the first signal is said at once with what it waits for and
    /// held, and a second ends the command at once; the held first is the task's first signal
    /// when the task exists.
    /// (`mutation: the signals held to the end of the request`: no line, and no leaving.)
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_a_second_signal_in_the_request_ends_the_command() {
        static LEFT: AtomicU32 = AtomicU32::new(0);
        fn leave(_: &Leaving<'_>) {
            LEFT.fetch_add(1, Ordering::SeqCst);
        }
        let signals = signals_that_leave_into(leave);
        let (fake, step) = step();
        signals.requesting(in_request(), |_| {
            signals.arrived();
            assert_eq!(signals.lines(), ["first"], "the first is said at once");
            assert_eq!(LEFT.load(Ordering::SeqCst), 0, "the first does not leave");
            assert_eq!(signals.held(), 1, "and is held for the task");
            assert_eq!(fake.asked_no_new_action(), 0, "there is no task to ask");
            signals.arrived();
            assert_eq!(signals.lines(), ["first", "leaving"], "the second says why");
            assert_eq!(LEFT.load(Ordering::SeqCst), 1, "and the command leaves");
        });
        // A request that was answered before the second signal: the first is the task's.
        let signals = signals_that_leave_into(leave);
        signals.requesting(in_request(), |_| signals.arrived());
        signals.bind_step(&step);
        assert_eq!(fake.asked_no_new_action(), 1, "the held first, taken");
        assert_eq!(signals.stage(), PAUSE);
        assert_eq!(LEFT.load(Ordering::SeqCst), 1, "nothing left again");
    }

    /// REQ-CLI-005 (handoff 019b, item 5; external design §19.2): **the first signal's line says
    /// which pause it is**, by the runtime's answer to the stop request: a step holds the task, the
    /// pause is taken when it has finished (today's line); no step was in flight, the pause was
    /// applied (`pauses now`).
    /// (`mutation: the first line always today's line`: the second case says the first's words.)
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_the_first_signals_line_says_which_pause_it_is() {
        for (pausing, line) in [
            (Pausing::AtBoundary, messages::SIGNAL_PAUSING),
            (
                Pausing::Now,
                "stop signal: the task pauses now: no step was in flight",
            ),
        ] {
            let signals = Arc::new(Signals::new());
            let (fake, step) = step();
            *fake.pausing.lock().unwrap() = Some(pausing);
            signals.stopped(&step, grace());
            assert_eq!(signals.lines(), [line], "{pausing:?}");
        }
        // An action that cannot be undone in flight is waited for, whichever pause it is.
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        *fake.pausing.lock().unwrap() = Some(Pausing::Now);
        fake.running(Some("rypsok.send"));
        signals.stopped(&step, grace());
        assert_eq!(signals.lines(), [waiting()]);
    }

    /// REQ-CLI-005 (handoff 019c, items 7 and 8; external design §19.2): **a refusal because the
    /// task is over says no pause line, and a second signal says no cancel line.** A held first
    /// signal is sent as a stop at the boundary when the command binds; the task may have ended
    /// since, and the runtime refuses (`StateError`), or the task was deleted and the runtime does
    /// not know it (`NotFound`). The follower then says nothing of a pause that will not come, and
    /// a second signal says nothing of a cancel and sends nothing: the task's own end is what the
    /// command reports. A refusal for another reason keeps the line that was always said.
    /// (`mutation: the fix undone`: the refusal is said as the pause at the boundary; `mutation:
    /// the second signal`: the cancel branch ignores that the task is over.)
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_a_refusal_because_the_task_ended_says_no_pause_line() {
        use mimlys_core::runtime::RuntimeError;
        use mimlys_core::task::StateError;
        let refusal = || {
            Err(RuntimeError::State(StateError::Illegal {
                from: "completed".into(),
                input: "pause".into(),
            }))
        };
        let unknown = || {
            Err(RuntimeError::NotFound {
                what: "task".into(),
            })
        };
        // The task has ended, or is gone: no line, and no line at a second or a third signal, and
        // nothing sent to the step.
        for answer in [refusal(), unknown()] {
            let pausing = pausing_of(answer, || true);
            assert_eq!(pausing, Pausing::Over);
            let signals = Arc::new(Signals::new());
            let (fake, step) = step();
            *fake.pausing.lock().unwrap() = Some(pausing);
            signals.stopped(&step, grace());
            assert!(signals.lines().is_empty(), "{:?}", signals.lines());
            signals.stopped(&step, grace());
            signals.stopped(&step, grace());
            settle().await;
            assert!(signals.lines().is_empty(), "{:?}", signals.lines());
            assert_eq!(fake.interrupted_anyway(), 0, "nothing sent");
            assert_eq!(fake.interrupted(), 0, "nothing sent");
        }
        // The gone task is Over whether or not the task is read as ended.
        assert_eq!(pausing_of(unknown(), || false), Pausing::Over);
        // A refusal while the task has not ended: today's line, and a second signal still cancels.
        assert_eq!(pausing_of(refusal(), || false), Pausing::AtBoundary);
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        *fake.pausing.lock().unwrap() = Some(Pausing::AtBoundary);
        signals.stopped(&step, grace());
        signals.stopped(&step, grace());
        assert_eq!(
            signals.lines(),
            [
                messages::SIGNAL_PAUSING.to_owned(),
                messages::SIGNAL_CANCELLING.to_owned()
            ]
        );
        assert_eq!(fake.interrupted_anyway(), 1);
    }

    /// REQ-CLI-005 (item 5): what the runtime answered is what is told. `Reply::Task` is the pause
    /// applied; `Reply::Noted` the pause noted for the step's end; an unknown task (deleted
    /// meanwhile) says none (`Over`, item 8); anything else the line that was always said.
    #[test]
    fn req_cli_005_the_runtimes_answer_tells_the_pause() {
        use mimlys_core::runtime::RuntimeError;
        assert_eq!(
            pausing_of(
                Err(RuntimeError::NotFound {
                    what: "task".into()
                }),
                || false
            ),
            Pausing::Over
        );
        assert_eq!(
            pausing_of(
                Ok(Reply::Interrupted {
                    step_in_flight: true
                }),
                || false
            ),
            Pausing::AtBoundary
        );
    }

    /// REQ-CLI-005 (handoff 019b, items 1 and 2): the window gives the request's id to the
    /// request, and the second signal's leaving is given that id, the leaving line as the document's
    /// message, and whether the command writes JSON.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_the_second_signal_leaves_with_the_id_the_request_was_given() {
        static SEEN: Mutex<Vec<(String, String, bool)>> = Mutex::new(Vec::new());
        fn leave(left: &Leaving<'_>) {
            SEEN.lock().unwrap().push((
                left.request.to_string(),
                left.message.to_owned(),
                left.json,
            ));
        }
        let signals = signals_that_leave_into(leave);
        let mut said = in_request();
        said.json = true;
        let given = signals.requesting(said, |id| {
            signals.arrived();
            signals.arrived();
            id.to_string()
        });
        let seen = SEEN.lock().unwrap().clone();
        assert_eq!(
            seen,
            [(given, "leaving".to_owned(), true)],
            "the id of the request, the leaving line and JSON"
        );
        // Each request is given an id of its own.
        let one = signals.requesting(in_request(), |id| id);
        let another = signals.requesting(in_request(), |id| id);
        assert_ne!(one, another);
    }

    /// REQ-CLI-005 (handoff 019b, item 4): **a signal that came before the request is said when
    /// the window opens, and is the first**; the next one leaves. Two before it: the first is said
    /// and the command leaves as the window opens.
    /// (`mutation: the held signal not said at the window`: no line, and no leaving.)
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_a_signal_just_before_the_request_is_said_when_it_is_sent() {
        static LEFT: AtomicU32 = AtomicU32::new(0);
        fn leave(_: &Leaving<'_>) {
            LEFT.fetch_add(1, Ordering::SeqCst);
        }
        let signals = signals_that_leave_into(leave);
        signals.arrived();
        assert!(
            signals.lines().is_empty(),
            "no window yet: held without a line"
        );
        signals.requesting(in_request(), |_| {
            assert_eq!(signals.lines(), ["first"], "said as the window opens");
            assert_eq!(
                LEFT.load(Ordering::SeqCst),
                0,
                "the first signal does not leave"
            );
            signals.arrived();
            assert_eq!(signals.lines(), ["first", "leaving"], "the next leaves");
            assert_eq!(LEFT.load(Ordering::SeqCst), 1);
        });
        assert_eq!(
            signals.held(),
            2,
            "both are held for the task, if it is followed"
        );
        // Two before the window: the first is said, and the second leaves as it opens.
        let signals = signals_that_leave_into(leave);
        signals.arrived();
        signals.arrived();
        signals.requesting(in_request(), |_| ());
        assert_eq!(signals.lines(), ["first", "leaving"]);
        assert_eq!(LEFT.load(Ordering::SeqCst), 2);
        // No signal before it: nothing is said when it opens.
        let signals = signals_that_leave_into(leave);
        signals.requesting(in_request(), |_| ());
        assert!(signals.lines().is_empty());
    }

    /// REQ-CLI-005 (handoff 019b-2, item 1; external design §19.2): a command that sends one
    /// request after another and sends none after the first signal (`task prune`): a signal that
    /// came **while a window was open** was said then, and is **not said again** at the next
    /// window, which sends nothing; a signal that came **between two windows** sends nothing
    /// either, and the second signal leaves as in any window.
    /// (`mutation: the prune's first line said at every window`: the next window says the first
    /// line again, as the window that is not opened.)
    #[test]
    fn req_cli_005_a_request_is_not_sent_after_the_first_signal_and_the_line_is_said_once() {
        static LEFT: AtomicU32 = AtomicU32::new(0);
        fn leave(_: &Leaving<'_>) {
            LEFT.fetch_add(1, Ordering::SeqCst);
        }
        // A signal during the first request: said once, the request goes on, and the next window
        // sends nothing and says nothing more.
        let signals = signals_that_leave_into(leave);
        let sent = signals.requesting_unless_stopped(in_request(), |_| {
            signals.arrived();
            "first deletion"
        });
        assert_eq!(
            sent,
            Some("first deletion"),
            "the request in flight finishes"
        );
        assert_eq!(signals.lines(), ["first"]);
        let mut sent_again = false;
        for _ in 0..3 {
            let sent = signals.requesting_unless_stopped(in_request(), |_| {
                sent_again = true;
            });
            assert_eq!(sent, None, "nothing is sent after the first signal");
        }
        assert!(!sent_again);
        assert_eq!(
            signals.lines(),
            ["first"],
            "said once, at every window it was not"
        );
        assert_eq!(
            LEFT.load(Ordering::SeqCst),
            0,
            "the first signal never leaves"
        );
        // A signal between two requests: nothing is sent after it, and no line is said (no
        // request is in flight for it to be about).
        let signals = signals_that_leave_into(leave);
        assert_eq!(
            signals.requesting_unless_stopped(in_request(), |_| 1),
            Some(1)
        );
        signals.arrived();
        assert_eq!(signals.requesting_unless_stopped(in_request(), |_| 2), None);
        assert!(signals.lines().is_empty());
        // The second signal, in a window, leaves as ever.
        let signals = signals_that_leave_into(leave);
        signals.requesting_unless_stopped(in_request(), |_| {
            signals.arrived();
            signals.arrived();
        });
        assert_eq!(signals.lines(), ["first", "leaving"]);
        assert_eq!(LEFT.load(Ordering::SeqCst), 1);
        // No signal: every window is opened.
        let signals = signals_that_leave_into(leave);
        for n in 0..3 {
            assert_eq!(
                signals.requesting_unless_stopped(in_request(), |_| n),
                Some(n)
            );
        }
    }

    /// REQ-CLI-005 (handoff 019b-2, item 2): the first line of `grant` and `revoke` says the
    /// pause that follows when the command follows the task (no `--json`), and the wait for the
    /// step in flight when the task is running; a task that is not running has the line of a
    /// request that starts the task; `--json` follows nothing, and has the alone line.
    /// (`mutation: grant of a running task with today's alone line`.)
    #[test]
    fn req_cli_005_the_first_line_of_a_grant_says_the_pause_that_follows() {
        assert_eq!(
            grant_first_line(false, true),
            messages::SIGNAL_REQUEST_WAITS_THEN_PAUSES
        );
        assert_eq!(
            grant_first_line(false, false),
            messages::SIGNAL_REQUEST_BEING_HANDLED
        );
        for running in [true, false] {
            assert_eq!(
                grant_first_line(true, running),
                messages::SIGNAL_REQUEST_BEING_HANDLED_ALONE,
                "--json follows no task"
            );
        }
    }

    /// REQ-MDL-010 (handoff 019b, item 7): a follower that meets the event `task.model_changed`
    /// says the notice when **only the event says it**, and does not say it again when the start
    /// said it first; an event of another name says nothing.
    /// (`mutation: the follower's notice said again after the start said it`.)
    #[test]
    fn req_mdl_010_the_follower_says_the_notice_from_the_event_once() {
        use mimlys_core::clock::{Clock, FakeClock};
        use mimlys_core::event::{Actor, Event, EventRecord};
        use mimlys_core::hash::hash_bytes;
        use mimlys_core::ids::{EventId, ScriptedIds};
        use mimlys_core::newer::Read;
        let ids = ScriptedIds::default();
        let record = |event: Event| {
            Read::Known(EventRecord {
                event_id: EventId::new(&ids),
                at: FakeClock::default().now(),
                actor: Actor::Runtime,
                task_id: None,
                step_id: None,
                action_id: None,
                policy_hash: hash_bytes(b"policy"),
                request_id: None,
                event,
            })
        };
        let changed = |was: &str, now: &str| {
            record(Event::TaskModelChanged {
                backend: "follower-test".into(),
                was: was.into(),
                now: now.into(),
            })
        };
        // Only the event says it: the follower says it, once, however many times it is met.
        assert!(say_model_change(&changed("m-1", "m-2")));
        assert!(!say_model_change(&changed("m-1", "m-2")));
        // The start said it first: the follower does not say it again.
        assert!(crate::output::model_changed_notice(
            "follower-test",
            "m-2",
            "m-3"
        ));
        assert!(!say_model_change(&changed("m-2", "m-3")));
        // An event that is no change of model says nothing.
        assert!(!say_model_change(&record(Event::StepStarted)));
    }

    /// REQ-MDL-010 (handoff 019b-2, item 3): **`print_new` says the notice** of the event
    /// `task.model_changed` it prints, in the start's words, once: a follower that meets the event
    /// among the events it prints says it, and the start (or another follower) finds it said.
    /// (`mutation: print_new does not call say_model_change`: the notice is not said, and the
    /// call below says it.)
    #[test]
    fn req_mdl_010_print_new_says_the_notice_of_the_event_it_prints() {
        use mimlys_core::clock::{Clock, FakeClock};
        use mimlys_core::event::{Actor, Event, EventRecord};
        use mimlys_core::hash::hash_bytes;
        use mimlys_core::ids::{EventId, ScriptedIds};
        use mimlys_core::spi::Persistence;
        use mimlys_core::spi::fake::{FakePersistence, FakeToolProvider, FakeWorkspaces};
        let ids = ScriptedIds::default();
        let task_id = TaskId::from_uuid(uuid::Uuid::from_u128(0x19b2));
        let persistence = Arc::new(FakePersistence::default());
        for event in [
            Event::StepStarted,
            Event::TaskModelChanged {
                backend: "print-new-test".into(),
                was: "m-1".into(),
                now: "m-2".into(),
            },
        ] {
            persistence
                .append_event(&EventRecord {
                    event_id: EventId::new(&ids),
                    at: FakeClock::default().now(),
                    actor: Actor::Runtime,
                    task_id: Some(task_id),
                    step_id: None,
                    action_id: None,
                    policy_hash: hash_bytes(b"policy"),
                    request_id: None,
                    event,
                })
                .unwrap();
        }
        let reader = Reader::new(
            persistence,
            Arc::new(FakeWorkspaces::new(Arc::new(FakeToolProvider::new(vec![])))),
            Arc::new(FakeClock::default()),
        );
        let mut interaction = crate::prompt::Scripted {
            decision: crate::prompt::Decision::Approve,
            answer: String::new(),
        };
        let mut position = 0;
        let printed = print_new(
            &reader,
            task_id,
            &mut position,
            &mut interaction,
            &Output::muted(),
        )
        .unwrap();
        assert!(printed.step_started, "both events were printed");
        assert_eq!(position, 2);
        assert!(
            !crate::output::model_changed_notice("print-new-test", "m-1", "m-2"),
            "print_new said the notice of the event it printed: it is said once"
        );
    }

    /// REQ-CLI-005, handoff 014e-6: outside the request (before it is sent, after it is answered:
    /// no time worth a line) the signals are held without a line, and none ends the command. (A
    /// signal that came before the window is said when it opens: handoff 019b, item 4, below.)
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_signals_outside_the_request_are_held_and_end_nothing() {
        static LEFT: AtomicU32 = AtomicU32::new(0);
        fn leave(_: &Leaving<'_>) {
            LEFT.fetch_add(1, Ordering::SeqCst);
        }
        let signals = signals_that_leave_into(leave);
        signals.requesting(in_request(), |_| ());
        signals.arrived();
        signals.arrived();
        assert_eq!(signals.held(), 2);
        assert!(
            signals.lines().is_empty(),
            "nothing said: {:?}",
            signals.lines()
        );
        assert_eq!(LEFT.load(Ordering::SeqCst), 0);
    }

    /// REQ-CLI-005, handoff 014e-6: the window ends when the request does, also when it panics.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_the_window_of_the_request_ends_with_it() {
        static LEFT: AtomicU32 = AtomicU32::new(0);
        fn leave(_: &Leaving<'_>) {
            LEFT.fetch_add(1, Ordering::SeqCst);
        }
        let signals = signals_that_leave_into(leave);
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            signals.requesting(in_request(), |_| panic!("the request failed"))
        }));
        assert!(unwound.is_err());
        signals.arrived();
        signals.arrived();
        assert_eq!(LEFT.load(Ordering::SeqCst), 0, "no window is left open");
        assert!(signals.lines().is_empty());
    }

    /// REQ-CLI-005, handoff 014e-5: two signals before the task is bound are its first and its
    /// second, in order.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_two_signals_before_the_task_is_known_are_its_first_and_second() {
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        signals.arrived();
        signals.arrived();
        assert_eq!(signals.held(), 2);
        signals.bind_step(&step);
        assert_eq!(fake.asked_no_new_action(), 1);
        assert_eq!(fake.interrupted_anyway(), 1);
        assert_eq!(signals.stage(), CANCEL);
    }

    /// REQ-CLI-005, handoff 010e-3: the first signal asks for no new action
    /// first and looks at what is in flight after, so that an action that slips
    /// in is either not started or seen by the look.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_the_first_signal_makes_its_request_before_it_looks() {
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        signals.stopped(&step, grace());
        assert_eq!(fake.asked_no_new_action(), 1);
        assert_eq!(
            fake.order.lock().unwrap()[..2],
            ["start_no_new_action", "irreversible"],
            "the request is made before the look"
        );
        assert_eq!(
            fake.interrupted(),
            0,
            "the first request interrupts nothing"
        );
        signals.stopped(&step, grace());
        assert_eq!(
            fake.asked_no_new_action(),
            1,
            "the second signal asks for the stronger request, which implies it"
        );
    }

    /// REQ-CLI-005, LIM-O1: with an action that cannot be undone in flight, the
    /// first signal says at once that the process waits for it, and the grace
    /// passes without anything being interrupted (the action's own deadline
    /// bounds the wait): neither what can be undone, which is not in flight, nor
    /// the action.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_the_first_signal_waits_for_an_action_that_cannot_be_undone() {
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        fake.running(Some("rypsok.send"));
        signals.stopped(&step, grace());
        assert!(
            signals.waiting_said(),
            "said at the signal, not at the grace"
        );
        settle().await;
        tokio::time::advance(grace() * 3).await;
        settle().await;
        assert_eq!(fake.interrupted(), 0, "not at the grace either");
        assert_eq!(fake.interrupted_anyway(), 0);
        assert_eq!(signals.stage(), PAUSE, "the pause waits for the step's end");
        assert_eq!(signals.lines(), [waiting()], "said once, nothing else");
        signals.applied();
        assert_eq!(signals.stage(), NONE);
    }

    /// REQ-CLI-005: the waiting is said once, however often it is looked at.
    #[test]
    fn req_cli_005_the_waiting_is_said_once() {
        let signals = Signals::new();
        let in_flight = InFlight::Action {
            tool: "rypsok.send".into(),
            effect: EffectKind::ExternalWrite,
        };
        assert!(!signals.waiting_said());
        assert!(signals.say_waiting(&in_flight), "the first time it is said");
        assert!(!signals.say_waiting(&in_flight), "not again");
        assert!(signals.waiting_said());
        assert_eq!(signals.lines().len(), 1);
    }

    /// REQ-CLI-005 (handoff 010e-3, item 4): the step is between its model
    /// request and an action that cannot be undone when the signal comes (nothing
    /// in flight), and the action starts before the grace. The grace finds it: the
    /// wait is said, nothing is interrupted, and no line speaks of an
    /// interruption, neither then nor at the step's end, for the step was not
    /// interrupted. Before the line moved to the step's end, the watchdog's line
    /// could be printed in this race and the wait said after it.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_an_action_that_cannot_be_undone_seen_at_the_grace_is_waited_for_and_nothing_is_said_interrupted()
     {
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        signals.stopped(&step, grace());
        settle().await;
        assert_eq!(signals.lines(), [messages::SIGNAL_PAUSING]);
        fake.running(Some("rypsok.send"));
        tokio::time::advance(grace() + std::time::Duration::from_millis(50)).await;
        settle().await;
        assert_eq!(fake.interrupted(), 0, "the action is not interrupted");
        assert!(signals.waiting_said(), "said at the grace");
        assert_eq!(
            signals.lines(),
            [messages::SIGNAL_PAUSING.to_owned(), waiting()]
        );
        // The step ends by itself and the pause is taken: nothing was interrupted.
        signals.report_interruption(false);
        signals.report_interruption(true);
        assert!(!said_interrupted(&signals), "{:?}", signals.lines());
    }

    /// REQ-CLI-005 (handoff 010e-3, item 4): when the watchdog did interrupt the
    /// step and it ended `cancelled`, the step's end says so, once, and says that
    /// the workspace changes were rolled back only when the step wrote a rollback.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_the_interruption_is_said_after_the_step_ended_and_the_rollback_only_when_there_was_one()
     {
        for rolled_back in [false, true] {
            let signals = Arc::new(Signals::new());
            let (fake, step) = step();
            signals.stopped(&step, grace());
            settle().await;
            tokio::time::advance(grace() + std::time::Duration::from_millis(50)).await;
            settle().await;
            assert_eq!(fake.interrupted(), 1);
            assert!(!said_interrupted(&signals), "not at the grace");
            signals.report_interruption(rolled_back);
            signals.report_interruption(rolled_back);
            let said = signals.lines();
            let interrupted: Vec<&String> = said
                .iter()
                .filter(|l| l.contains("so it was interrupted"))
                .collect();
            assert_eq!(interrupted.len(), 1, "said once: {said:?}");
            assert_eq!(
                interrupted[0],
                &messages::signal_interrupted(grace().as_secs(), rolled_back)
            );
            assert_eq!(
                interrupted[0].contains("workspace changes were rolled back"),
                rolled_back,
                "{}",
                interrupted[0]
            );
        }
    }

    /// REQ-CLI-005, handoff 010f item 3 (the arm failure of run 43784914996): the
    /// watchdog fires while the step is in flight, but the step ends by itself
    /// (its action finished; only its writes were left) and the request it left
    /// makes the next step end `cancelled` at its boundary, having done nothing.
    /// Nothing was interrupted, so nothing is said: the line says that the step
    /// was interrupted only when the step it is about ended so. Before the fix the
    /// next step's cancellation was taken for the interrupted one's, and the line
    /// was said above an action that had `succeeded`.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_a_step_that_ended_by_itself_after_the_grace_is_not_said_interrupted() {
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        // The step in flight begins, then the first signal, then the grace.
        signals.step_begins();
        signals.stopped(&step, grace());
        settle().await;
        tokio::time::advance(grace() + std::time::Duration::from_millis(50)).await;
        settle().await;
        assert_eq!(fake.interrupted(), 1, "the watchdog fired mid-step");
        // The step ended `continued`; `drive` pauses, applies the pause and begins
        // the next step, which ends `cancelled` at its boundary.
        signals.applied();
        signals.step_begins();
        signals.report_interruption(false);
        assert!(
            !said_interrupted(&signals),
            "nothing was interrupted: {:?}",
            signals.lines()
        );
        // The step that the watchdog did interrupt is still said.
        let signals = Arc::new(Signals::new());
        let (_, second) = self::step();
        signals.step_begins();
        signals.stopped(&second, grace());
        settle().await;
        tokio::time::advance(grace() + std::time::Duration::from_millis(50)).await;
        settle().await;
        signals.report_interruption(false);
        assert!(said_interrupted(&signals), "{:?}", signals.lines());
    }

    /// REQ-CLI-005: the second signal interrupts anyway at once, and a pause applied
    /// meanwhile does not take it back (a signal between `drive` reading the
    /// stage and marking the pause applied); the first signal's watchdog finds
    /// the cancel stage and stays quiet.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_the_second_signal_interrupts_anyway_and_is_not_taken_back() {
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        signals.stopped(&step, grace());
        signals.stopped(&step, grace());
        assert_eq!(signals.stage(), CANCEL);
        assert_eq!(fake.interrupted_anyway(), 1);
        signals.applied();
        assert_eq!(
            signals.stage(),
            CANCEL,
            "marking the pause applied leaves the cancellation"
        );
        tokio::time::advance(grace() * 2).await;
        settle().await;
        assert_eq!(fake.interrupted(), 0, "the watchdog stayed quiet");
        assert_eq!(fake.interrupted_anyway(), 1);
    }

    /// REQ-CLI-005: the second signal during the wait for an action that cannot
    /// be undone interrupts it (the step is asked to stop anyway), and the
    /// stage is the cancellation, which `drive` does not turn into a plain
    /// `cancelled` for an action whose outcome is unknown. The line predicts
    /// nothing about the outcome.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_the_second_signal_interrupts_the_action_that_was_waited_for() {
        let signals = Arc::new(Signals::new());
        let (fake, step) = step();
        fake.running(Some("rypsok.send"));
        signals.stopped(&step, grace());
        assert!(signals.waiting_said());
        assert_eq!(fake.interrupted_anyway(), 0, "the first signal waits");
        signals.stopped(&step, grace());
        assert_eq!(fake.interrupted_anyway(), 1);
        assert_eq!(signals.stage(), CANCEL);
        assert_eq!(
            signals.lines(),
            [
                waiting(),
                "stop signal: interrupting rypsok.send although it cannot be undone".to_owned()
            ]
        );
    }

    /// REQ-CLI-005 (handoff 010e-3, item 3): the waiting line names the effect, in
    /// the words of external design §19.2, and ends with how to interrupt anyway.
    /// An effect that cannot be in flight as an action that cannot be undone, or
    /// the store's inability to say, gets the line that says mimlys cannot tell.
    #[test]
    fn req_cli_005_the_waiting_line_names_the_effect() {
        let line = |effect| messages::signal_waiting("rypsok.send", effect);
        assert_eq!(
            line(EffectKind::ExternalWrite),
            "waiting for rypsok.send to finish: it changes something outside this machine and cannot be undone; press Ctrl-C again to interrupt it anyway"
        );
        assert_eq!(
            line(EffectKind::HostWrite),
            "waiting for rypsok.send to finish: it changes files outside the task's workspace and cannot be undone; press Ctrl-C again to interrupt it anyway"
        );
        assert_eq!(
            line(EffectKind::ExternalRead),
            "waiting for rypsok.send to finish: it has sent a request outside this machine that cannot be taken back; press Ctrl-C again to interrupt it anyway"
        );
        let cannot_tell = "waiting for the action in flight to finish: mimlys cannot tell whether it can be undone; press Ctrl-C again to interrupt it anyway";
        assert_eq!(messages::signal_waiting_unknown(), cannot_tell);
        assert_eq!(InFlight::Unknown.waiting_line(), cannot_tell);
        for effect in [
            EffectKind::None,
            EffectKind::WorkspaceRead,
            EffectKind::WorkspaceWrite,
            EffectKind::HostRead,
        ] {
            assert_eq!(line(effect), cannot_tell, "{effect:?}");
        }
        // The line a lost look at the store gives, and the name the second signal's line uses.
        assert_eq!(
            InFlight::Unknown.name(),
            messages::SIGNAL_UNKNOWN_ACTION,
            "no tool to name"
        );
    }

    /// REQ-CLI-005, REQ-PERS-008 (handoff 010e-3, item 7): the words say what
    /// happened in the user's words, none of them says "boundary", and the unknown
    /// outcome covers every cause: the line and the halt text do not claim that
    /// the action was interrupted, or that the runtime stopped.
    #[test]
    fn req_cli_005_the_messages_speak_the_users_words() {
        assert_eq!(
            messages::signal_interrupted(grace().as_secs(), false),
            "the step was still running 4 seconds after the stop signal, so it was interrupted; the task is paused"
        );
        assert_eq!(
            messages::signal_interrupted(grace().as_secs(), true),
            "the step was still running 4 seconds after the stop signal, so it was interrupted, and its workspace changes were rolled back; the task is paused"
        );
        assert_eq!(
            messages::signal_interrupting_anyway("rypsok.send"),
            "stop signal: interrupting rypsok.send although it cannot be undone"
        );
        assert_eq!(
            messages::unknown_action_line("a1", "rypsok.send", EffectKind::ExternalWrite),
            "outcome unknown: action a1 (rypsok.send, external_write) did not finish by itself and cannot be undone; check what it did before relying on it"
        );
        assert_eq!(
            messages::halt_text(mimlys_core::task::HaltReason::UnknownOutcome),
            "an action that cannot be undone did not finish by itself (the runtime stopped, it was interrupted, or it reached a limit), so what it did is unknown; check before resuming"
        );
        let all = [
            messages::SIGNAL_PAUSING.to_owned(),
            messages::SIGNAL_CANCELLING.to_owned(),
            messages::signal_interrupted(grace().as_secs(), false),
            messages::signal_interrupted(grace().as_secs(), true),
            waiting(),
            messages::signal_waiting_unknown(),
            messages::signal_interrupting_anyway("t"),
            messages::unknown_action_line("a", "t", EffectKind::ExternalWrite),
            messages::halt_text(mimlys_core::task::HaltReason::UnknownOutcome).to_owned(),
        ];
        for message in &all {
            assert!(
                !message.to_lowercase().contains("boundary"),
                "not the user's word: {message}"
            );
        }
    }

    /// The signals of a prompt that waits for the user, over a queue that the stop is put to.
    fn at_a_prompt() -> (Arc<Signals>, crate::prompt::Queue) {
        use crate::prompt::{Lines, Queue};
        let queue = Queue::new();
        let signals = Arc::new(Signals::with_stop(queue.stop_handle()));
        (signals, queue)
    }

    /// REQ-CLI-005: a stop signal that comes while a prompt waits for the user
    /// ends the wait and does nothing else: no pause is asked, nothing is cancelled
    /// or interrupted, and no line is said (the process says its one line when the
    /// prompt has returned).
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_a_stop_signal_at_a_prompt_ends_the_wait_and_asks_nothing_of_the_step() {
        use crate::prompt::Input;
        let (signals, mut queue) = at_a_prompt();
        let (fake, step) = step();
        assert!(signals.begin_prompt());
        signals.stopped(&step, grace());
        assert_eq!(
            queue.next_within(std::time::Duration::from_secs(60)),
            Some(Input::Stop),
            "the wait was ended"
        );
        assert!(signals.end_prompt(), "the prompt knows that it was stopped");
        // A further signal is taken the same way: the process is leaving.
        signals.stopped(&step, grace());
        settle().await;
        tokio::time::advance(grace() * 3).await;
        settle().await;
        assert_eq!(fake.asked_no_new_action(), 0);
        assert_eq!(fake.interrupted(), 0);
        assert_eq!(fake.interrupted_anyway(), 0);
        assert!(signals.lines().is_empty(), "{:?}", signals.lines());
        assert_eq!(signals.stage(), NONE);
    }

    /// REQ-CLI-005: a prompt that was not stopped leaves the signals as they were:
    /// a signal after it is the first one of the step that follows.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_a_prompt_that_returned_leaves_the_signals_as_they_were() {
        let (signals, _queue) = at_a_prompt();
        let (fake, step) = step();
        assert!(signals.begin_prompt());
        assert!(!signals.end_prompt(), "no stop came");
        signals.stopped(&step, grace());
        assert_eq!(fake.asked_no_new_action(), 1, "the ordinary first signal");
        assert_eq!(signals.stage(), PAUSE);
        assert_eq!(signals.lines(), [messages::SIGNAL_PAUSING.to_owned()]);
    }

    /// REQ-CLI-005: no prompt is shown once a stop signal has come: one that came
    /// while the step that led to the prompt was running, or to an earlier prompt.
    #[tokio::test(start_paused = true)]
    async fn req_cli_005_no_prompt_is_shown_after_a_stop_signal() {
        let (signals, _queue) = at_a_prompt();
        let (_fake, step) = step();
        signals.stopped(&step, grace());
        assert!(!signals.begin_prompt(), "the signal came before the prompt");
        assert!(signals.end_prompt(), "and the prompt stays stopped");
        let (signals, _queue) = at_a_prompt();
        assert!(signals.begin_prompt());
        signals.stopped(&step, grace());
        assert!(!signals.begin_prompt(), "nor does a second prompt wait");
    }

    /// REQ-CLI-005: the line said at a prompt is true and in the user's words:
    /// the task still waits, and it says how to decide or answer, never that the
    /// task pauses or is cancelled.
    #[test]
    fn req_cli_005_the_line_at_a_prompt_says_what_is_true() {
        use mimlys_core::task::WaitKind;
        assert_eq!(
            messages::signal_at_prompt("t1", WaitKind::Approval),
            "stop signal: t1 is still waiting for your approval; decide later with mimlys approve t1 or mimlys reject t1"
        );
        assert_eq!(
            messages::signal_at_prompt("t1", WaitKind::Question),
            "stop signal: t1 is still waiting for your answer; answer later with mimlys answer t1 <text>"
        );
        assert_eq!(
            messages::signal_at_prompt("t1", WaitKind::Plan),
            "stop signal: t1 is still waiting for your approval of its plan; decide later with mimlys approve t1 or mimlys reject t1"
        );
        for kind in [WaitKind::Approval, WaitKind::Question, WaitKind::Plan] {
            let line = messages::signal_at_prompt("t1", kind).to_lowercase();
            assert!(!line.contains("paus") && !line.contains("cancel"), "{line}");
        }
    }
}
