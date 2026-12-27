//! The socket behind the same client (RFC 014, Amendment 1, item 1; external design §4, §19.5;
//! REQ-ARCH-009): a [`Transport`] that sends the client's envelopes to the daemon of the store.
//!
//! **One connection per request**, made, greeted and closed for it: a stop signal's request is
//! never held behind a request that waits for the step in flight (a cancel waits for it, a grant
//! too), and a connection that breaks takes one request with it, which the client sends once
//! more. **One more connection follows**: a subscription, over which the daemon tells the
//! follower, by a frame, that something changed (readers stay direct: the follower reads the
//! store, REQ-PERS-013), with the poll of LIM-O15 as its safety.
//!
//! A connection that breaks while a request is in flight, or that cannot be made, is
//! [`ConnectionBroken`]: whether the request took effect is the store's to say, and the client
//! sends it again under its own id. **Each break says whether any byte of the request can have
//! left** (external design §19.5): not sent is said only when that is certain, and a command
//! whose request was not sent did nothing.

use crate::client::{ConnectionBroken, Transport, daemon_lost};
use crate::config::Loaded;
use crate::daemon::connect::{self, Daemon, Reach};
use crate::daemon::plat;
use crate::daemon::wire::{
    self, ProbeFailure, RefusalKind, Reply, Request, ToolchainAnswer, ToolchainFailure,
    ToolchainRequest,
};
use crate::probe::drive::Stop;
use crate::probe::run::Ended;
use mimlys_core::api::{Envelope, Line, Notice, Outcome, Response};
use mimlys_core::guard::Guarded;
use mimlys_core::ids::{RequestId, TaskId};
use mimlys_core::runtime::RuntimeError;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

/// The test seam of the repeat after a break: `MIMLYS_DAEMON_CUT_ANSWER=<request name>` makes a
/// **daemon** (in a debug build only) apply the first request of that name and close the
/// connection without answering, as a connection that broke after the request was applied and
/// before its answer was read. Nothing else reads it.
pub const CUT_ANSWER_ENV: &str = "MIMLYS_DAEMON_CUT_ANSWER";

/// The test seam of a request that took effect on a task that is deleted since
/// (`MIMLYS_DAEMON_DELETE_AFTER_CUT`, with [`CUT_ANSWER_ENV`]; a debug build only): after the cut
/// answer, the daemon deletes the request's task before the client asks again.
pub const DELETE_AFTER_CUT_ENV: &str = "MIMLYS_DAEMON_DELETE_AFTER_CUT";

/// How often the client looks for a stop signal to forward to a probe that runs in the daemon.
const FORWARD_POLL: std::time::Duration = std::time::Duration::from_millis(50);

/// The test seam of a daemon that goes away under a request (handoff 018g-4):
/// `MIMLYS_CLIENT_HOLD_AT_THE_REQUEST=<directory>` makes a **client** (in a debug build only)
/// stop before it writes a request, and again once it has, as the daemon's holds do. The step is
/// `before-<name>` or `after-<name>`, the name a control request's own (of one that changes
/// state), `probe` or `toolchain`;
/// and `spawned`, once a command under `serve = "on_demand"` has started its daemon and before it
/// looks for it.
pub const HOLD_AT_THE_REQUEST_ENV: &str = "MIMLYS_CLIENT_HOLD_AT_THE_REQUEST";

/// The seam: see [`HOLD_AT_THE_REQUEST_ENV`].
fn hold_at_the_request(when: &str, request: &Request) {
    let name = match request {
        // An ask changes nothing and is not held.
        Request::Control { envelope } if envelope.request.changes_state() => {
            envelope.request.name()
        }
        Request::Probe { .. } => "probe",
        Request::Toolchain { .. } => "toolchain",
        _ => return,
    };
    crate::daemon::server::hold_at(HOLD_AT_THE_REQUEST_ENV, &format!("{when}-{name}"));
}

/// A writer that notes whether any byte written through it can have left.
struct Leaving<'a, W> {
    to: &'a mut W,
    left: bool,
}

/// A failed write of which it is certain that nothing left: the other end was gone already, or
/// the call was interrupted before it did anything. Anything else is in doubt.
fn nothing_left(kind: std::io::ErrorKind) -> bool {
    use std::io::ErrorKind::{BrokenPipe, Interrupted, NotConnected};
    matches!(kind, BrokenPipe | NotConnected | Interrupted)
}

impl<W: Write> Write for Leaving<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let written = self.to.write(buf);
        self.left |= match &written {
            Ok(n) => *n > 0,
            Err(e) => !nothing_left(e.kind()),
        };
        written
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.to.flush()
    }
}

/// Writes a request to the daemon; a failure says whether any of it can have left.
pub fn write_request(to: &mut impl Write, request: &Request) -> Result<(), ConnectionBroken> {
    hold_at_the_request("before", request);
    let mut leaving = Leaving { to, left: false };
    let written = wire::write(&mut leaving, request);
    written.map_err(|e| ConnectionBroken {
        detail: e.to_string(),
        sent: leaving.left,
    })?;
    hold_at_the_request("after", request);
    Ok(())
}

/// A break of which nothing of the request left.
fn unsent(detail: String) -> ConnectionBroken {
    ConnectionBroken {
        detail,
        sent: false,
    }
}

/// A break after the request left.
fn left(detail: String) -> ConnectionBroken {
    ConnectionBroken { detail, sent: true }
}

/// What a `toolchain` request that was answered came to.
enum Told {
    /// What the daemon did: its answer, or its failure at it.
    Done(Box<Result<ToolchainAnswer, crate::app::AppError>>),
    /// The daemon did not take the request: it is stopping, or cannot take this client.
    Declined(crate::app::AppError),
}

/// What a connection attempt came to.
enum Attempt {
    Usable(Box<Daemon>),
    /// The daemon refuses this client for good (another version, or a refusal it makes on
    /// purpose), with the refusal's own kind.
    Refused(wire::Refusal),
    /// No daemon answered.
    Broken(String),
}

/// The transport to the daemon of one store.
pub struct Socket {
    run_dir: PathBuf,
    data_dir: PathBuf,
    loaded: Loaded,
    changed: Arc<Notify>,
    /// The follower's subscription, once begun.
    subscribed: AtomicBool,
    ended: Arc<AtomicBool>,
    /// Lock: recovered. One assignment.
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// A request that may change something can have left.
    change_left: AtomicBool,
    /// A daemon was reached by this transport (a request or the subscription).
    met: Arc<AtomicBool>,
    /// The daemon was reached and is gone now (RFC 020, Amendment 1).
    gone: Arc<AtomicBool>,
}

impl Socket {
    /// The transport to the daemon of `data_dir`, found in the registry's directory `run_dir`,
    /// speaking for the configuration `loaded`.
    pub fn new(run_dir: PathBuf, data_dir: PathBuf, loaded: Loaded) -> Arc<Self> {
        Arc::new(Self {
            run_dir,
            data_dir,
            loaded,
            changed: Arc::new(Notify::new()),
            subscribed: AtomicBool::new(false),
            ended: Arc::new(AtomicBool::new(false)),
            thread: Mutex::new(None),
            change_left: AtomicBool::new(false),
            met: Arc::new(AtomicBool::new(false)),
            gone: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Writes a request on a greeted connection; `changes` says whether it may change something.
    fn write(
        &self,
        daemon: &mut Daemon,
        request: &Request,
        changes: bool,
    ) -> Result<(), ConnectionBroken> {
        let written = write_request(&mut daemon.stream, request);
        if changes
            && written
                .as_ref()
                .map_or_else(|broken| broken.sent, |()| true)
        {
            self.change_left.store(true, Ordering::SeqCst);
        }
        written
    }

    fn attempt(&self) -> Attempt {
        match connect::reach(&self.run_dir, &self.data_dir, &self.loaded) {
            Ok(Reach::Daemon(daemon)) if daemon.usable() => {
                self.met.store(true, Ordering::SeqCst);
                Attempt::Usable(daemon)
            }
            Ok(Reach::Daemon(daemon)) => Attempt::Refused(daemon.refusal()),
            Ok(_) => Attempt::Broken("no daemon answers".to_owned()),
            Err(e) => Attempt::Broken(e.to_string()),
        }
    }

    /// One request over a connection of its own.
    fn once(&self, request: Request) -> Result<Reply, ConnectionBroken> {
        let mut daemon = match self.attempt() {
            Attempt::Usable(daemon) => daemon,
            Attempt::Refused(refusal) => return Err(unsent(refusal.shown())),
            Attempt::Broken(message) => return Err(unsent(message)),
        };
        self.write(&mut daemon, &request, false)?;
        wire::read(&mut daemon.stream).map_err(|e| left(e.to_string()))
    }

    /// The probe of one backend, asked of the daemon on a connection of its own, which stays open
    /// until the answer. Each stop signal the command receives is forwarded to the daemon on it,
    /// and a client that goes away ends the connection, which the daemon takes as the first one.
    /// Not sent again after a break: a probe that was cut was stopped and deleted what it made, and
    /// the user asks again.
    fn probe_through(
        &self,
        backend: &str,
        stop: &Arc<Stop>,
    ) -> Result<Ended, crate::app::AppError> {
        // A daemon this client cannot use is `unavailable`, `component: "daemon"`; what the
        // daemon says of the probe itself, in words, is its own failure (handoff 018a-4).
        let unusable = crate::app::AppError::daemon_unusable::<String>;
        let lost = |sent: bool, detail: &str| {
            crate::app::AppError::Runtime(daemon_lost(sent, detail, "mimlys status"))
        };
        let mut daemon = match self.attempt() {
            Attempt::Usable(daemon) => daemon,
            Attempt::Refused(refusal) if refusal.kind == RefusalKind::Stopping => {
                return Err(lost(false, &refusal.shown()));
            }
            Attempt::Refused(refusal) => return Err(refusal.error()),
            Attempt::Broken(message) => return Err(lost(false, &message)),
        };
        let probe = Request::Probe {
            backend: backend.to_owned(),
        };
        self.write(&mut daemon, &probe, true)
            .map_err(|broken| lost(broken.sent, &broken.detail))?;
        let mut writer = daemon
            .stream
            .try_clone()
            .map_err(|e| lost(true, &e.to_string()))?;
        let over = Arc::new(AtomicBool::new(false));
        let forwarding = {
            let (over, stop) = (Arc::clone(&over), Arc::clone(stop));
            std::thread::spawn(move || {
                let mut sent = 0;
                while !over.load(Ordering::SeqCst) {
                    while sent < stop.signalled() {
                        sent += 1;
                        let _ = wire::write(&mut writer, &Request::StopProbe);
                    }
                    std::thread::sleep(FORWARD_POLL);
                }
            })
        };
        let reply = wire::read::<Reply>(&mut daemon.stream);
        over.store(true, Ordering::SeqCst);
        let _ = forwarding.join();
        match reply.map_err(|e| lost(true, &e.to_string()))? {
            Reply::Probed { ended } => Ok(*ended),
            Reply::ProbeFailed { failure } => Err(match failure {
                ProbeFailure::Runtime { error } => crate::app::AppError::Runtime(error),
                // The daemon's failure of the probe, with the kind it said (handoff 018a-5).
                ProbeFailure::Other { message, said } => {
                    crate::app::AppError::reported(said, message)
                }
            }),
            Reply::Refused { refusal } => Err(refusal.error()),
            other => Err(unusable(format!(
                "the daemon answered {other:?} to a probe"
            ))),
        }
    }

    /// One `toolchain` request over a connection of its own: what the daemon answered, or that
    /// the connection broke.
    fn toolchain_once(
        &self,
        id: RequestId,
        request: &ToolchainRequest,
    ) -> Result<Told, ConnectionBroken> {
        let unusable = crate::app::AppError::daemon_unusable::<String>;
        let done = |result| Told::Done(Box::new(result));
        let mut daemon = match self.attempt() {
            Attempt::Usable(daemon) => daemon,
            Attempt::Refused(refusal) if refusal.kind == RefusalKind::Stopping => {
                return Err(unsent(refusal.shown()));
            }
            // A refusal is the daemon's answer, and no connection that broke.
            Attempt::Refused(refusal) => return Ok(Told::Declined(refusal.error())),
            Attempt::Broken(message) => return Err(unsent(message)),
        };
        let sent = Request::Toolchain {
            request_id: id,
            what: request.clone(),
        };
        self.write(&mut daemon, &sent, true)?;
        Ok(
            match wire::read::<Reply>(&mut daemon.stream).map_err(|e| left(e.to_string()))? {
                Reply::Toolchain { answer } => done(Ok(*answer)),
                Reply::ToolchainFailed { failure } => done(Err(match failure {
                    ToolchainFailure::Held { dir } => crate::app::AppError::Permissions(
                        mimlys_exec::confine::dacl_wait::Refusal::Held { dir },
                    ),
                    ToolchainFailure::LockUnavailable { dir, system_error } => {
                        crate::app::AppError::Permissions(
                            mimlys_exec::confine::dacl_wait::Refusal::LockUnavailable {
                                dir,
                                system_error,
                            },
                        )
                    }
                    ToolchainFailure::Unusable { detail } => {
                        return Ok(Told::Declined(unusable(detail)));
                    }
                    // The daemon's failure, with the kind it said (handoff 018a-5).
                    ToolchainFailure::Other { detail, said } => {
                        crate::app::AppError::reported(said, detail)
                    }
                })),
                Reply::Refused { refusal } => Told::Declined(refusal.error()),
                other => done(Err(unusable(format!(
                    "the daemon answered {other:?} to a toolchain request"
                )))),
            },
        )
    }

    /// A `toolchain` request, made once, and again under the same id if the connection broke
    /// before the answer: the daemon answers the second with what the first did. `revoke --all`
    /// is not sent again (the daemon stops as it runs it), and says how to run it again.
    fn toolchain_through(
        &self,
        id: RequestId,
        request: &ToolchainRequest,
    ) -> Result<ToolchainAnswer, crate::app::AppError> {
        let once_only = matches!(request, ToolchainRequest::RevokeAll);
        let first = match self.toolchain_once(id, request) {
            Ok(Told::Done(result)) => return *result,
            Ok(Told::Declined(refusal)) => return Err(refusal),
            Err(broken) => broken,
        };
        // As a control request (§19.5): it can have acted when either sending of it can have
        // left.
        let (sent, detail) = if once_only {
            (first.sent, first.detail)
        } else {
            match self.toolchain_once(id, request) {
                Ok(Told::Done(result)) => return *result,
                Ok(Told::Declined(refusal)) if first.sent => (true, refusal.to_string()),
                Ok(Told::Declined(refusal)) => return Err(refusal),
                Err(second) => (first.sent || second.sent, second.detail),
            }
        };
        let mut lost = daemon_lost(sent, &detail, "mimlys toolchain list");
        // `revoke --all` has words of its own for what to run.
        if once_only
            && sent
            && let RuntimeError::DaemonLost { detail: words, .. } = &mut lost
        {
            *words = crate::messages::toolchain_revoke_all_connection_lost(&detail);
        }
        Err(crate::app::AppError::Runtime(lost))
    }

    /// Begins the subscription: a thread that holds a connection and notifies the follower of
    /// each frame the daemon sends over it.
    fn subscribe(&self) {
        if self.subscribed.swap(true, Ordering::SeqCst) {
            return;
        }
        let (run_dir, data_dir, loaded) = (
            self.run_dir.clone(),
            self.data_dir.clone(),
            self.loaded.clone(),
        );
        let (changed, ended, met, gone) = (
            Arc::clone(&self.changed),
            Arc::clone(&self.ended),
            Arc::clone(&self.met),
            Arc::clone(&self.gone),
        );
        let spawned = std::thread::Builder::new()
            .name("daemon-subscription".into())
            .spawn(move || {
                // A subscription that breaks is made again for as long as the transport lives:
                // the follower's poll covers the moments between.
                while !ended.load(Ordering::SeqCst) {
                    let found = connect::reach(&run_dir, &data_dir, &loaded);
                    // A daemon that was reached and has no socket now is gone: the follower is
                    // woken to look, and ends if the store still has its task `running`.
                    if met.load(Ordering::SeqCst) && matches!(found, Ok(Reach::None | Reach::Dead))
                    {
                        gone.store(true, Ordering::SeqCst);
                        changed.notify_one();
                    }
                    let Ok(Reach::Daemon(mut daemon)) = found else {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        continue;
                    };
                    met.store(true, Ordering::SeqCst);
                    gone.store(false, Ordering::SeqCst);
                    if !daemon.usable()
                        || wire::write(&mut daemon.stream, &Request::Subscribe).is_err()
                    {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        continue;
                    }
                    // The daemon beats every couple of seconds: a connection that is silent for
                    // longer than that is gone.
                    let _ = plat::set_timeouts(
                        &daemon.stream,
                        Some(std::time::Duration::from_secs(10)),
                        None,
                    );
                    while let Ok(reply) = wire::read::<Reply>(&mut daemon.stream) {
                        if matches!(reply, Reply::Changed) {
                            changed.notify_one();
                        }
                        if ended.load(Ordering::SeqCst) {
                            return;
                        }
                    }
                }
            });
        if let Ok(handle) = spawned {
            *self.thread.recovered() = Some(handle);
        }
    }
}

impl Transport for Socket {
    fn send(
        &self,
        envelope: Envelope,
        notice: &dyn Fn(Notice),
    ) -> Result<Response, ConnectionBroken> {
        let request_id = envelope.request_id;
        let mut daemon = match self.attempt() {
            Attempt::Usable(daemon) => daemon,
            // A daemon that refuses because it is ending is one that goes away before the request
            // is sent (§19.5).
            Attempt::Refused(refusal) if refusal.kind == RefusalKind::Stopping => {
                return Err(unsent(refusal.shown()));
            }
            // A refusal is the daemon's answer, and no connection that broke: it is not repeated.
            Attempt::Refused(refusal) => {
                return Ok(Response {
                    request_id,
                    outcome: Outcome::Failed(refusal.runtime_error()),
                });
            }
            Attempt::Broken(message) => return Err(unsent(message)),
        };
        let changes = envelope.request.changes_state();
        let control = Request::Control {
            envelope: Box::new(envelope),
        };
        self.write(&mut daemon, &control, changes)?;
        loop {
            match wire::read::<Reply>(&mut daemon.stream).map_err(|e| left(e.to_string()))? {
                Reply::Notice { notice: n } => notice(n),
                Reply::Control { answer } => return Ok(*answer),
                Reply::Refused { refusal } => {
                    return Ok(Response {
                        request_id,
                        outcome: Outcome::Failed(refusal.runtime_error()),
                    });
                }
                other => {
                    return Err(left(format!(
                        "the daemon answered {other:?}, not a response"
                    )));
                }
            }
        }
    }

    fn attach(&self, task_id: TaskId) {
        self.subscribe();
        let _ = self.once(Request::Attach { task_id });
    }

    fn changes(&self) -> Arc<Notify> {
        self.subscribe();
        Arc::clone(&self.changed)
    }

    fn failure(&self, task_id: TaskId) -> Option<RuntimeError> {
        match self.once(Request::Failure { task_id }) {
            Ok(Reply::Failure { error }) => error,
            _ => None,
        }
    }

    fn probe(
        &self,
        backend: &str,
        stop: &Arc<Stop>,
    ) -> Option<Result<Ended, crate::app::AppError>> {
        Some(self.probe_through(backend, stop))
    }

    fn served(&self) -> bool {
        true
    }

    fn daemon_gone(&self) -> bool {
        self.gone.load(Ordering::SeqCst)
    }

    fn change_may_have_left(&self) -> bool {
        self.change_left.load(Ordering::SeqCst)
    }

    fn toolchain_in_daemon(&self) -> bool {
        true
    }

    fn toolchain(
        &self,
        id: RequestId,
        request: &ToolchainRequest,
    ) -> Option<Result<ToolchainAnswer, crate::app::AppError>> {
        Some(self.toolchain_through(id, request))
    }

    fn queued(&self, task_id: TaskId) -> Option<Line> {
        match self.once(Request::Queue { task_id }) {
            Ok(Reply::Queue { line }) => line,
            _ => None,
        }
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        // The subscription ends with the transport; its thread is not waited for (it may be
        // reading), and the process ends with the command.
        self.ended.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests;
