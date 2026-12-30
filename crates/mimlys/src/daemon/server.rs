//! The daemon (RFC 014, Amendment 1; external design §19.5; REQ-ARCH-009, REQ-PERS-014,
//! REQ-SEC-016, REQ-SCHED-008, REQ-CLI-008): the process that owns a store and serves its
//! clients over the socket.
//!
//! **One owner, one scheduler.** The daemon is an [`App`] (which holds the store's lock for its
//! life) whose driver runs the steps of every client's tasks, in one line under LIM-X1. Its
//! clients open no store for writing and take no registry slots: the daemon takes its own, as any
//! runtime does, and is recorded in the registry as a daemon.
//!
//! **One connection, one thread.** Each connection is checked (the peer's user, the peer's tree),
//! greets (the hellos), and then carries requests, blocking where the request blocks, as the
//! in-process transport does. A request never waits behind another's, so that a stop signal's
//! request is not held by a request that waits for the step in flight.

use crate::app::{App, AppError, Fault, Host, os_user};
use crate::backends::Backend;
use crate::client::Transport as _;
use crate::config::Loaded;
use crate::daemon::plat::{self, Peer};
use crate::daemon::wire::{
    self, ClientHello, DaemonHello, DaemonStatus, HelloAnswer, ProbeFailure, Refusal, RefusalKind,
    Reply, Request, ToolchainFailure,
};
use crate::embedded::InProcess;
use crate::probe;
use crate::probe::drive::Stop;
use crate::probe::run::probe_backend;
use crate::registry::{Bounds, DaemonEntry, Handle, Registry};
use mimlys_core::api::{Envelope, Outcome, Response};
use mimlys_core::clock::{Clock, SystemClock};
use mimlys_core::event::{DaemonRefusalReason, Event};
use mimlys_core::guard::{Guarded, Waiting};
use mimlys_core::ids::{RequestId, SystemIds, TaskId};
use mimlys_core::limits::{LIM_O1_STOP_MS, LIM_O14_DAEMON_CONNECT_MS, LIM_O24_DAEMON_STOP_MS};
use mimlys_core::runtime::{RuntimeError, Session};
use mimlys_core::task::TaskState;
use mimlys_exec::frame::FrameError;
use mimlys_persist::sqlite::LIM_O3_LOCK_WAIT_MS;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The reason `daemon.refused` records for a peer of the daemon's own tree (§17.1).
const REFUSED_OWN_TREE: DaemonRefusalReason = DaemonRefusalReason::OwnTree;
/// The reason it records for a peer whose process id the system did not give (REQ-SEC-016).
const REFUSED_NO_PEER_PID: DaemonRefusalReason = DaemonRefusalReason::NoPeerPid;

/// How often an idle subscription writes to its client anyway, so that a client that has gone is
/// found by the failed write and its connection does not keep the daemon alive.
const SUBSCRIPTION_BEAT: Duration = Duration::from_secs(2);

/// How often a wait on the daemon's side (for a probe, for a task to pause) looks again.
const WAIT_POLL: Duration = Duration::from_millis(50);

/// What the daemon is started with.
pub struct Options {
    /// The idle time after which it exits; none for `never` (LIM-O13).
    pub idle: Option<Duration>,
    /// The log file, for `daemon status`.
    pub log: PathBuf,
}

/// The test seam of LIM-O13: `MIMLYS_DAEMON_IDLE_MS` replaces the configured idle time, in a
/// build with `debug_assertions` on only (as `MIMLYS_RUN_DIR` is): a test cannot wait a minute.
pub const IDLE_ENV: &str = "MIMLYS_DAEMON_IDLE_MS";

/// The idle time in force: the configured one, or, in a debug build, the seam's.
pub fn idle_in_force(configured: Option<Duration>) -> Option<Duration> {
    if cfg!(debug_assertions)
        && let Some(ms) = std::env::var(IDLE_ENV)
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
    {
        return Some(Duration::from_millis(ms));
    }
    configured
}

/// Everything the connection threads share.
pub struct Served {
    app: App,
    /// The runtime of the app, which the daemon owns.
    runtime: Arc<mimlys_core::runtime::Runtime>,
    transport: Arc<InProcess>,
    socket: PathBuf,
    config_hash: String,
    started: Instant,
    started_at: String,
    options: Options,
    /// The open connections, by the pid of the peer's process (none for a peer the system gave
    /// no pid for, which is refused at once): how many each process holds.
    connections: Connections,
    /// The requests being handled now, which the daemon answers before it gives the store up.
    in_flight: InFlight,
    stopping: AtomicBool,
    /// Lock: recovered. One assignment.
    last_activity: Mutex<Instant>,
    /// Counts what the driver's host said changed; each subscriber waits for it to move.
    /// Lock: recovered. A counter changed by `+= 1`: a subscriber compares it with the last it saw and waits for it to move, and it wakes on its beat too (`SUBSCRIPTION_BEAT`), so a count lost is a change seen a beat late, never a wrong one.
    seen: (Mutex<u64>, Condvar),
    shutdown: tokio::sync::Notify,
    /// What the first `stop` answered, for the ones after it.
    /// Lock: recovered. `None` until the one assignment of the whole report at the very end of `stop`; `stop` holds the lock for the whole stop, so a second one waits and answers the same. A panic contained in the middle leaves `None`, and the next `stop` runs the stop again, which is whole: it sets the flag again, signals the probes again, finds the queue it drained empty, and a task it paused is no longer `running` (a pause is one transaction of the store). **What the second run cannot give back is the first one's list**: a task the first run paused is paused in the store (`mimlys task list` shows it) and is not in the second report's `paused`.
    stopped: Mutex<Option<StopReport>>,
    /// The stop handles of the probes that run now (`model probe` through the daemon): a stop of
    /// the daemon signals each, as a stop signal ends a probe of a command.
    /// Lock: recovered. A push and a retain.
    probes: Mutex<Vec<Arc<Stop>>>,
    /// The answers to the last `toolchain` requests, for a request sent once more.
    toolchain_done: RememberedToolchain,
    /// The test seam of the repeat after a break ([`CUT_ANSWER_ENV`]): the request whose first
    /// answer is not sent. Always none in a release.
    /// Lock: recovered. A test seam: read, and replaced by `None` in one assignment once its request has come; always `None` in a release.
    cut_answer: Mutex<Option<String>>,
}

/// What a stop did, by task: the tasks it paused, the tasks that waited in line, and the tasks it
/// could not pause because no step ran them (handoff 018b-8).
#[derive(Clone)]
struct StopReport {
    paused: Vec<String>,
    queued: Vec<String>,
    stalled: Vec<wire::StalledTask>,
}

/// The tasks a stop asks to pause: the tasks `running` in the store that are not stalled. A stalled
/// task has no step to take the pause: asking it would only hand the task to the driver again, and
/// whether that ends in a pause or in the same failure is not the stop's to depend on (handoff
/// 018b-8, item 4).
fn to_pause(running: Vec<TaskId>, stalled: &[TaskId]) -> Vec<TaskId> {
    running
        .into_iter()
        .filter(|id| !stalled.contains(id))
        .collect()
}

/// The tasks a stop still waits for: those it asked to pause (`asked`) that are `running` still and
/// that no step has failed for **by now.** A step that was in flight when the stop began and then
/// fails leaves its task `running` with nothing to take the pause: it is stalled from then on, and
/// the stop leaves it too, whichever side of the stop's first look the failure came (handoff
/// 018b-8, item 4).
fn still_to_wait_for(
    running_now: Vec<TaskId>,
    asked: &[TaskId],
    stalled: &[TaskId],
) -> Vec<TaskId> {
    running_now
        .into_iter()
        .filter(|id| asked.contains(id) && !stalled.contains(id))
        .collect()
}

/// The requests being handled now, each from its frame read to its reply written (external design
/// §19.5, the daemon's end). A request that passed the check of `stopping` before the daemon was
/// told to stop is still being applied when the daemon stops accepting: were the process to end
/// then, the request would have taken effect and its answer be lost, and were the store released
/// then, another process would write beside it.
#[derive(Default)]
struct InFlight {
    /// Lock: recovered. A counter.
    count: Mutex<usize>,
    none: Condvar,
}

impl InFlight {
    /// A request is being handled until the returned guard is dropped.
    fn begin(&self) -> Handling<'_> {
        *self.count.recovered() += 1;
        Handling(self)
    }

    /// Waits until no request is being handled, at most `within`; says whether none is.
    fn wait_for_none(&self, within: Duration) -> bool {
        let count = self.count.recovered();
        let (count, _) = self
            .none
            .wait_timeout_while_recovered(count, within, |count| *count > 0);
        *count == 0
    }
}

/// One request being handled, counted until it is dropped.
struct Handling<'a>(&'a InFlight);

impl Drop for Handling<'_> {
    fn drop(&mut self) {
        let mut count = self.0.count.recovered();
        *count -= 1;
        if *count == 0 {
            self.0.none.notify_all();
        }
    }
}

/// The answers to the last `toolchain` requests that took effect, by the id each came under: a
/// client that sends a request once more (its connection broke before the answer) gets the first
/// answer back, and a permission is never written twice nor a revoke answered "held nothing"
/// for a directory it has just freed. Only successes are kept: a request that failed took no
/// effect that the repeat would have to answer for.
/// Lock: recovered. One push or one pop of an answer; a remembered answer lost is a repeat that
/// is answered by doing the request again, as for a request never seen.
#[derive(Default)]
struct RememberedToolchain(Mutex<VecDeque<(RequestId, wire::ToolchainAnswer)>>);

impl RememberedToolchain {
    /// How many answers are kept.
    const KEPT: usize = 16;

    /// The answer to `id`: the one kept, or what `run` makes of it, kept when it succeeded. The
    /// lock is held while `run` runs, so a repeat that arrives while the first is still at work
    /// waits for it and is answered the same.
    fn answer(
        &self,
        id: RequestId,
        run: impl FnOnce() -> Result<wire::ToolchainAnswer, ToolchainFailure>,
    ) -> Result<wire::ToolchainAnswer, ToolchainFailure> {
        let mut kept = self.0.recovered();
        if let Some((_, answer)) = kept.iter().find(|(kept_id, _)| *kept_id == id) {
            return Ok(answer.clone());
        }
        let answer = run()?;
        if kept.len() >= Self::KEPT {
            kept.pop_front();
        }
        kept.push_back((id, answer.clone()));
        Ok(answer)
    }
}

/// A failure of a `toolchain` request as the wire says it: the refusals of the permissions' lock
/// keep their kind (`unavailable`, retrying is the remedy), the rest their words.
fn toolchain_failure(error: &AppError) -> ToolchainFailure {
    use mimlys_exec::confine::dacl_wait::Refusal;
    match error {
        AppError::Permissions(Refusal::Held { dir }) => ToolchainFailure::Held { dir: dir.clone() },
        AppError::Permissions(Refusal::LockUnavailable { dir, system_error }) => {
            ToolchainFailure::LockUnavailable {
                dir: dir.clone(),
                system_error: system_error.clone(),
            }
        }
        // The kind (and the component, and the keys of the detail) cross beside the words, so
        // that the client's error is the daemon's own (handoff 018a-5).
        other => ToolchainFailure::Other {
            detail: other.to_string(),
            said: other.said(),
        },
    }
}

/// The connections that are open, by the pid of the peer's process: a client **process** is what
/// `daemon status` counts (a follower holds one connection for as long as it follows, each request
/// its own for a moment, so the connections alone say little of how many terminals there are).
/// Lock: recovered. A counter per pid, changed by one increment or one decrement.
#[derive(Default)]
struct Connections(Mutex<BTreeMap<Option<u32>, u32>>);

impl Connections {
    /// A connection of the process `pid` is open until the returned guard is dropped.
    fn open(&self, pid: Option<u32>) -> OpenConnection<'_> {
        *self.0.recovered().entry(pid).or_insert(0) += 1;
        OpenConnection { of: self, pid }
    }

    /// Marks `ending` when no connection is open and `quiet` still holds, under the lock that a
    /// connection is opened under, and says whether it did. So a connection that is opened after
    /// this finds the mark, and one that was open before keeps the daemon: **no request is taken
    /// by a daemon that is about to end for having nothing to do** (external design §19.5, "A
    /// daemon met while it ends").
    fn end_if_none(&self, ending: &AtomicBool, quiet: impl FnOnce() -> bool) -> bool {
        let open = self.0.recovered();
        let end = open.is_empty() && quiet();
        if end {
            ending.store(true, Ordering::SeqCst);
        }
        end
    }

    /// How many processes hold a connection, and how many connections they hold.
    fn counts(&self) -> (u32, u32) {
        let open = self.0.recovered();
        (
            u32::try_from(open.len()).unwrap_or(u32::MAX),
            open.values().sum(),
        )
    }
}

/// One open connection, counted under its peer's process until it is dropped.
struct OpenConnection<'a> {
    of: &'a Connections,
    pid: Option<u32>,
}

impl Drop for OpenConnection<'_> {
    fn drop(&mut self) {
        let mut open = self.of.0.recovered();
        if let Some(count) = open.get_mut(&self.pid) {
            *count -= 1;
            if *count == 0 {
                open.remove(&self.pid);
            }
        }
    }
}

impl Served {
    fn touch(&self) {
        *self.last_activity.recovered() = Instant::now();
    }

    /// Whether the answer to a request of this name is the one the seam cuts (once).
    fn cut_answer_of(&self, name: &str) -> bool {
        let mut cut = self.cut_answer.recovered();
        if cut.as_deref() == Some(name) {
            *cut = None;
            return true;
        }
        false
    }

    fn session(&self) -> Session {
        Session {
            id: format!("pid:{}", std::process::id()),
            os_user: os_user(),
        }
    }

    /// The processes that lead a session the daemon made: the worker, the dependency step's
    /// worker, and every MCP server that runs. A peer in one of those sessions is the daemon's
    /// own tree. Asked at each connection of the live objects, so it is current by construction:
    /// a server that has just started is in it and one that has ended is not.
    #[cfg(unix)]
    fn session_leaders(&self) -> Vec<plat::Leader> {
        let mut leaders = Vec::new();
        leaders.extend(self.app.worker.process_id());
        if let Some(fetch) = &self.app.fetch_worker {
            leaders.extend(fetch.process_id());
        }
        leaders.extend(self.app.servers.process_ids());
        leaders
    }

    /// The Job Objects the daemon made for its own tree: the worker's, the dependency step's, and
    /// the one it put each tool server in. A peer in one of them is the daemon's own tree. Asked of
    /// the live objects at each connection, as on Unix.
    #[cfg(windows)]
    fn session_leaders(&self) -> Vec<plat::Leader> {
        let mut leaders = Vec::new();
        leaders.extend(self.app.worker.tree_job());
        if let Some(fetch) = &self.app.fetch_worker {
            leaders.extend(fetch.tree_job());
        }
        leaders.extend(crate::daemon::marks::jobs());
        leaders
    }

    /// The refusal of a peer that is the daemon's own tree, or that the daemon cannot tell from
    /// it, and the reason the audit records. A peer with no pid is refused (REQ-SEC-016): the
    /// check below needs the pid, and serving a peer it cannot check would fail open.
    fn refuse_peer(&self, peer: Peer) -> Option<(Refusal, DaemonRefusalReason)> {
        let tree = plat::judge_tree(peer, &self.session_leaders());
        let pid = peer.pid.unwrap_or_default();
        match tree {
            plat::Tree::Outside => None,
            plat::Tree::NoPid => Some((
                Refusal {
                    kind: RefusalKind::NoPeerPid,
                    message: crate::messages::daemon_no_peer_pid_refused(),
                    reference: None,
                },
                REFUSED_NO_PEER_PID,
            )),
            plat::Tree::Own | plat::Tree::Unreadable => {
                if tree == plat::Tree::Unreadable {
                    // A session that cannot be read is refused, never served.
                    tracing::warn!(pid, "the session of a client could not be read: refused");
                }
                Some((
                    Refusal {
                        kind: RefusalKind::OwnTree,
                        message: crate::messages::daemon_own_tree_refused(pid),
                        reference: None,
                    },
                    REFUSED_OWN_TREE,
                ))
            }
        }
    }

    /// What the hellos say about the client: the refusal that ends the connection, and the one
    /// that only refuses what changes state.
    fn judge(&self, salt: &str, client: &ClientHello) -> (Option<Refusal>, Option<Refusal>) {
        let mine = crate::daemon::wire::runtime_version();
        if client.runtime_version != mine {
            return (
                Some(Refusal {
                    kind: RefusalKind::Version,
                    message: crate::messages::daemon_version_refused(&client.runtime_version, mine),
                    reference: None,
                }),
                None,
            );
        }
        if client.config_hash != self.config_hash {
            return (
                None,
                Some(Refusal {
                    kind: RefusalKind::Configuration,
                    message: crate::messages::daemon_configuration_differs(),
                    reference: None,
                }),
            );
        }
        // A secret of the client's, or of the daemon's, whose keyed hash is not the other's.
        let ours = &self.app.loaded.secrets;
        let mut names: Vec<&str> = client.secrets.keys().map(String::as_str).collect();
        names.extend(ours.iter().map(|(n, _)| n.as_str()));
        names.sort_unstable();
        names.dedup();
        for name in names {
            let mine = ours
                .iter()
                .find(|(n, _)| n == name)
                .map(|(n, v)| wire::keyed_hash(salt, n, v));
            if mine.as_deref() != client.secrets.get(name).map(String::as_str) {
                return (
                    None,
                    Some(Refusal {
                        kind: RefusalKind::Secret,
                        message: crate::messages::daemon_secret_differs(name),
                        reference: Some(name.to_owned()),
                    }),
                );
            }
        }
        (None, None)
    }

    /// One connection, from its hello to its end. It is counted under its peer's process while it
    /// is open, and its beginning and its end are activity (LIM-O13).
    fn connection(&self, stream: &mut plat::Stream, peer: Peer) -> Result<(), FrameError> {
        let open = self.connections.open(peer.pid);
        self.touch();
        let result = self.serve_connection(stream, peer);
        drop(open);
        self.touch();
        result
    }

    fn serve_connection(&self, stream: &mut plat::Stream, peer: Peer) -> Result<(), FrameError> {
        let timeout = Some(Duration::from_millis(LIM_O14_DAEMON_CONNECT_MS));
        plat::set_timeouts(stream, timeout, timeout)?;
        let salt = wire::new_salt()?;
        wire::write(
            stream,
            &DaemonHello {
                protocol: wire::PROTOCOL.to_owned(),
                hello_version: wire::HELLO_VERSION,
                runtime_version: crate::daemon::wire::runtime_version().to_owned(),
                config_hash: self.config_hash.clone(),
                salt: salt.clone(),
            },
        )?;
        let hello: ClientHello = wire::read(stream)?;
        // The daemon's own tree is refused before anything it says is read, and the refusal is
        // recorded; so is a daemon that is stopping.
        let (mut refusal, writes_refused) = match self.refuse_peer(peer) {
            Some((refused, reason)) => {
                tracing::warn!(pid = ?peer.pid, reason = reason.as_str(), "a client was refused");
                if let Err(e) = self.runtime.record_server_events(&[Event::DaemonRefused {
                    reason,
                    peer_pid: peer.pid,
                }]) {
                    tracing::warn!("the refusal could not be recorded: {e}");
                }
                (Some(refused), None)
            }
            None => self.judge(&salt, &hello),
        };
        if refusal.is_none() && self.stopping.load(Ordering::SeqCst) {
            refusal = Some(Refusal {
                kind: RefusalKind::Stopping,
                message: crate::messages::daemon_stopping(),
                reference: None,
            });
        }
        let accepted = refusal.is_none();
        wire::write(
            stream,
            &HelloAnswer {
                accepted,
                refusal: refusal.clone(),
                writes_refused: writes_refused.clone(),
            },
        )?;
        // A peer of the own tree, or one that cannot be told from it, is read no further: not even
        // `stop`.
        if refusal
            .as_ref()
            .is_some_and(|r| matches!(r.kind, RefusalKind::OwnTree | RefusalKind::NoPeerPid))
        {
            return Ok(());
        }
        tracing::info!(pid = ?peer.pid, accepted, "client connected");
        plat::set_timeouts(stream, None, None)?;
        loop {
            let request: Request = match wire::read(stream) {
                Ok(request) => request,
                Err(FrameError::Eof) => return Ok(()),
                Err(e) => return Err(e),
            };
            mimlys_core::debug_seam::arm();
            // Counted until its reply is written, so that the daemon's end waits for it. A
            // subscription is not: it lasts as long as its client, and nothing is lost with it.
            let _handling =
                (!matches!(request, Request::Subscribe)).then(|| self.in_flight.begin());
            if let (Some(refusal), false) = (&refusal, matches!(request, Request::Stop)) {
                wire::write(
                    stream,
                    &Reply::Refused {
                        refusal: refusal.clone(),
                    },
                )?;
                return Ok(());
            }
            match request {
                Request::Stop => {
                    let report = self.stop();
                    wire::write(
                        stream,
                        &Reply::Stopped {
                            pid: std::process::id(),
                            paused: report.paused,
                            queued: report.queued,
                            stalled: report.stalled,
                        },
                    )?;
                    self.shutdown.notify_one();
                    return Ok(());
                }
                Request::Control { envelope } => {
                    // A test seam (debug builds): a request of the control API that panics,
                    // holding no lock, before anything of it was done.
                    let name = envelope.request.name();
                    mimlys_core::debug_seam::panic_at_when_armed_kind("daemon_request", name);
                    let changes = envelope.request.changes_state();
                    let task_of_request = envelope.request.task_id();
                    let answer = {
                        let cell = RefCell::new(&mut *stream);
                        self.control(*envelope, peer, writes_refused.as_ref(), &|notice| {
                            let _ =
                                wire::write(&mut **cell.borrow_mut(), &Reply::Notice { notice });
                        })
                    };
                    // The seam: applied, and not answered yet.
                    if changes {
                        hold_the_answer(name);
                    }
                    // The seam: the request was applied, and the connection ends before the answer.
                    if self.cut_answer_of(name) {
                        // With `MIMLYS_DAEMON_DELETE_AFTER_CUT`, the task is deleted before the
                        // client asks again: a request that took effect, whose task is gone.
                        if let (true, Some(task_id)) = (
                            cfg!(debug_assertions)
                                && std::env::var_os(crate::daemon::transport::DELETE_AFTER_CUT_ENV)
                                    .is_some(),
                            task_of_request,
                        ) {
                            let _ = crate::client::Transport::send(
                                &*self.transport,
                                Envelope {
                                    request_id: RequestId::new(&SystemIds),
                                    session: self.session(),
                                    request: mimlys_core::api::Request::DeleteTask {
                                        task_id,
                                        audit: false,
                                    },
                                },
                                &|_| {},
                            );
                        }
                        return Ok(());
                    }
                    wire::write(
                        stream,
                        &Reply::Control {
                            answer: Box::new(answer),
                        },
                    )?;
                    // The seam (debug builds): what a seam that waits for an answer waits for.
                    if changes {
                        mimlys_core::debug_seam::answered();
                    }
                }
                Request::Attach { task_id } => {
                    crate::client::Transport::attach(&*self.transport, task_id);
                    wire::write(stream, &Reply::Attached)?;
                }
                Request::Failure { task_id } => {
                    let error = crate::client::Transport::failure(&*self.transport, task_id);
                    wire::write(stream, &Reply::Failure { error })?;
                }
                Request::Queue { task_id } => {
                    let line = self.transport.driver().queued(task_id);
                    wire::write(stream, &Reply::Queue { line })?;
                }
                Request::Status => {
                    wire::write(
                        stream,
                        &Reply::Status {
                            status: Box::new(self.status()),
                        },
                    )?;
                }
                Request::Subscribe => {
                    wire::write(stream, &Reply::Subscribed)?;
                    return self.subscription(stream);
                }
                Request::Probe { backend } => {
                    // The probe writes to the store (a task of its own, deleted when it ends): a
                    // client whose configuration or secrets differ may not ask for it, as for
                    // any request that changes state.
                    if let Some(refusal) = &writes_refused {
                        wire::write(
                            stream,
                            &Reply::Refused {
                                refusal: refusal.clone(),
                            },
                        )?;
                        return Ok(());
                    }
                    let reply = self.probe(stream, &backend)?;
                    wire::write(stream, &reply)?;
                    // The connection is the probe's alone: the thread that watched it for a stop
                    // request ends with it.
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                    return Ok(());
                }
                // A stop request with no probe to stop is nothing.
                Request::StopProbe => {}
                Request::Toolchain {
                    request_id,
                    what: request,
                } => {
                    // It writes the machine's permissions and the record of them: a client whose
                    // configuration or secrets differ may not ask for it, as for any request that
                    // changes state.
                    if let Some(refusal) = &writes_refused {
                        wire::write(
                            stream,
                            &Reply::Refused {
                                refusal: refusal.clone(),
                            },
                        )?;
                        return Ok(());
                    }
                    let name = request.name();
                    let (reply, ends) = self.toolchain(request_id, request);
                    // The seam: the request was applied, and the connection ends before the answer.
                    if self.cut_answer_of(name) {
                        return Ok(());
                    }
                    wire::write(stream, &reply)?;
                    if ends {
                        self.shutdown.notify_one();
                        return Ok(());
                    }
                }
            }
        }
    }

    /// A connection that is told, by a frame, that something changed. It ends when the client
    /// goes (a write fails) or the daemon stops.
    fn subscription(&self, stream: &mut plat::Stream) -> Result<(), FrameError> {
        let (lock, changed) = &self.seen;
        let mut seen = *lock.recovered();
        loop {
            let moved = {
                let guard = lock.recovered();
                let (guard, _) =
                    changed
                        .wait_timeout_while_recovered(guard, SUBSCRIPTION_BEAT, |now| *now == seen);
                let now = *guard;
                let moved = now != seen;
                seen = now;
                moved
            };
            // A beat with nothing changed is also a frame: a follower looks again, and a client
            // that has gone is found here.
            let _ = moved;
            wire::write(stream, &Reply::Changed)?;
            if self.stopping.load(Ordering::SeqCst) {
                return Ok(());
            }
        }
    }

    /// A request of the control API, as a client of this connection sends it: under the session
    /// the daemon verified (the peer's process, as the system reports it, and the daemon's own
    /// user), never the one the client wrote; refused while the daemon stops, and, when the
    /// client's configuration or a secret differs, refused if it changes state.
    fn control(
        &self,
        envelope: Envelope,
        peer: Peer,
        writes_refused: Option<&Refusal>,
        notice: &dyn Fn(mimlys_core::api::Notice),
    ) -> Response {
        let refuse = |error: RuntimeError| Response {
            request_id: envelope.request_id,
            outcome: Outcome::Failed(error),
        };
        // A daemon that cannot take this client's request (it is stopping, or runs another
        // configuration or secret) is `unavailable`, `component: "daemon"`, naming the command
        // that helps (handoff 018a-4).
        if self.stopping.load(Ordering::SeqCst) {
            return refuse(RuntimeError::DaemonUnusable {
                detail: crate::messages::daemon_unusable(&crate::messages::daemon_stopping()),
            });
        }
        if envelope.request.changes_state()
            && let Some(refusal) = writes_refused
        {
            return refuse(RuntimeError::DaemonUnusable {
                detail: crate::messages::daemon_unusable(&refusal.message),
            });
        }
        let envelope = Envelope {
            session: Session {
                id: peer.session_id(),
                os_user: os_user(),
            },
            ..envelope
        };
        let request_id = envelope.request_id;
        crate::client::Transport::send(&*self.transport, envelope, notice).unwrap_or_else(
            // An in-process transport does not break; said anyway, never panicked.
            |broken| Response {
                request_id,
                outcome: Outcome::Failed(RuntimeError::DaemonUnusable {
                    detail: crate::messages::daemon_unusable(&broken.detail),
                }),
            },
        )
    }

    fn status(&self) -> DaemonStatus {
        let runtime = &self.runtime;
        let waiting_user = runtime
            .persistence()
            .tasks_in_state("waiting_user")
            .unwrap_or_default();
        // Client processes, by the peer's pid, and the connections they hold (the connection that
        // asks for this is one of them).
        let (clients, connections) = self.connections.counts();
        DaemonStatus {
            pid: std::process::id(),
            runtime_version: crate::daemon::wire::runtime_version().to_owned(),
            started_at: self.started_at.clone(),
            uptime_secs: self.started.elapsed().as_secs(),
            socket: self.socket.to_string_lossy().into_owned(),
            config_hash: self.config_hash.clone(),
            clients,
            connections,
            running: runtime.running_tasks().unwrap_or_default(),
            queued: self.transport.driver().waiting(),
            waiting_user,
            stalled: self.stalled_report(),
            log: self.options.log.to_string_lossy().into_owned(),
            idle_secs: self.options.idle.map(|d| d.as_secs()),
        }
    }

    /// Signals every probe that runs, and waits for each to end (within LIM-O24).
    fn stop_probes(&self) {
        let signal = |stops: &[Arc<Stop>]| stops.iter().for_each(|s| s.signal());
        let begun = Instant::now();
        let cap = Duration::from_millis(LIM_O24_DAEMON_STOP_MS);
        let grace = Duration::from_millis(LIM_O1_STOP_MS.unsigned_abs());
        let mut signalled = 0;
        loop {
            let running = self.probes.recovered().clone();
            if running.is_empty() || begun.elapsed() >= cap {
                return;
            }
            // One signal at once, and a second after the grace of the first (it interrupts
            // anyway; no tool of the probe's has an effect that cannot be undone).
            let due = if begun.elapsed() >= grace { 2 } else { 1 };
            while signalled < due {
                signal(&running);
                signalled += 1;
            }
            std::thread::sleep(WAIT_POLL);
        }
    }

    /// Stops: new requests are refused (`stopping`), the line starts nothing more, every running
    /// task pauses at its boundary (REQ-CLI-005: an execution within LIM-O2, an action that
    /// cannot be undone waited for to its own deadline), and the daemon lists what it paused and
    /// what waited in line. **Nothing resumes**: that is the user's, or `restart`'s, for exactly
    /// the tasks this paused. Called by a second stop, it waits for the first and answers the same.
    ///
    /// **A task no step runs** (its step failed and nothing handed it over since: stalled) **is not
    /// paused and not waited for**: it stays `running` for the next start's recovery, and the report
    /// lists it apart, with its failure (handoff 018b-8). Which side of the stop a task is on does
    /// not depend on when its step failed: one that failed before the stop is left out of the pause
    /// requests, and one that fails while the stop waits is left out of the wait.
    fn stop(&self) -> StopReport {
        let mut done = self.stopped.recovered();
        if let Some(answer) = done.as_ref() {
            return answer.clone();
        }
        self.stopping.store(true, Ordering::SeqCst);
        // A probe that runs is stopped as a stop signal stops one, and waited for before the
        // tasks are looked at: its task is the probe's, deleted when it ends, never a task the
        // user paused.
        self.stop_probes();
        // The line starts nothing more. A task that waited in it to be resumed stays as it was; a
        // task that waited to be driven (no step in flight: at its boundary) is paused at once
        // (handoff 018b-12, item 1) and listed with the tasks this stop paused.
        let drained = self.transport.driver().drain_waiting(&self.session());
        let queued: Vec<String> = drained
            .queued
            .into_iter()
            .map(|id| id.to_string())
            .collect();
        let runtime = &self.runtime;
        // A task whose step failed is `running` in the store with nothing to run it: no step will
        // take a pause for it, so the stop does not wait for one (handoff 018b-7). It stays as it
        // is, and the next start's recovery finds it.
        let stalled_now = || -> Vec<TaskId> {
            self.transport
                .driver()
                .stalled_tasks()
                .into_iter()
                .map(|s| s.task_id)
                .collect()
        };
        let running = to_pause(runtime.running_tasks().unwrap_or_default(), &stalled_now());
        let session = self.session();
        let send = |request: mimlys_core::api::Request| {
            let _ = crate::client::Transport::send(
                &*self.transport,
                Envelope {
                    request_id: RequestId::new(&SystemIds),
                    session: session.clone(),
                    request,
                },
                &|_| {},
            );
        };
        for task_id in &running {
            send(mimlys_core::api::Request::StopAtBoundary { task_id: *task_id });
        }
        // The first stop signal's rules: a pause is taken at the boundary; what has not paused a
        // second before LIM-O1 is asked to stop what can be undone; an action that cannot be
        // undone is waited for, up to its own deadline.
        let begun = Instant::now();
        let watchdog = Duration::from_millis(LIM_O1_STOP_MS.unsigned_abs().saturating_sub(1000));
        let cap = Duration::from_millis(LIM_O24_DAEMON_STOP_MS);
        let mut interrupted = false;
        loop {
            // A step that fails during the wait leaves its task `running` with nothing to take
            // the pause: it is not waited for either.
            let still = still_to_wait_for(
                runtime.running_tasks().unwrap_or_default(),
                &running,
                &stalled_now(),
            );
            if still.is_empty() || begun.elapsed() >= cap {
                break;
            }
            if !interrupted && begun.elapsed() >= watchdog {
                interrupted = true;
                for task_id in &still {
                    send(mimlys_core::api::Request::InterruptStep { task_id: *task_id });
                }
            }
            std::thread::sleep(WAIT_POLL);
        }
        let paused: Vec<String> = running
            .iter()
            .filter(|id| {
                matches!(
                    runtime.persistence().load_task(**id),
                    Ok(Some(task)) if task.state == TaskState::Paused
                )
            })
            .map(ToString::to_string)
            .chain(drained.paused.into_iter().map(|id| id.to_string()))
            .collect();
        let stalled = self.stalled_report();
        tracing::info!(
            paused = paused.len(),
            queued = queued.len(),
            stalled = stalled.len(),
            "the daemon stops"
        );
        let report = StopReport {
            paused,
            queued,
            stalled,
        };
        *done = Some(report.clone());
        report
    }

    /// The tasks no step runs, with their failures, as the wire says them: still `running` in the
    /// store, their step failed, and nothing has handed them over since.
    fn stalled_report(&self) -> Vec<wire::StalledTask> {
        self.transport
            .driver()
            .stalled_tasks()
            .into_iter()
            .map(wire::StalledTask::from)
            .collect()
    }

    /// `mimlys model probe` for one backend, run here: the probe builds a runtime of its own over
    /// the store, and the daemon is the process that holds it (REQ-PERS-014). The same code runs
    /// as in embedded mode ([`probe_backend`]), over the daemon's own store handle; nothing of it
    /// is the daemon's own task, and no second process owns the store. A stop request on the
    /// connection (or the connection's end) stops the probe as a signal stops one, and so does a
    /// stop of the daemon ([`Served::stop`]).
    fn probe(&self, stream: &mut plat::Stream, name: &str) -> Result<Reply, FrameError> {
        if self.stopping.load(Ordering::SeqCst) {
            return Ok(Reply::ProbeFailed {
                failure: ProbeFailure::Runtime {
                    error: RuntimeError::DaemonUnusable {
                        detail: crate::messages::daemon_unusable(
                            &crate::messages::daemon_stopping(),
                        ),
                    },
                },
            });
        }
        let failed = |e: AppError| Reply::ProbeFailed {
            failure: match e {
                AppError::Runtime(error) => ProbeFailure::Runtime { error },
                // The kind crosses beside the words (handoff 018a-5).
                other => ProbeFailure::Other {
                    message: other.to_string(),
                    said: other.said(),
                },
            },
        };
        // One task runs at a time (LIM-X1), the probe's own included: with one running, the
        // runtime would refuse the probe's task with no name to give. Said here, naming it.
        // The tasks a step runs, which is what the probe's runtime counts too (it holds this
        // runtime's own set of the tasks no step runs): a stalled task holds no place and does not
        // refuse the probe (handoff 018b-12, item 3).
        if let Some(running) = self
            .runtime
            .running_tasks()
            .ok()
            .and_then(|r| r.first().copied())
        {
            return Ok(Reply::ProbeFailed {
                failure: ProbeFailure::Runtime {
                    error: RuntimeError::Conflict {
                        detail: crate::messages::daemon_probe_refused_for_task(
                            &running.to_string(),
                        ),
                        with: Some(running),
                    },
                },
            });
        }
        // The same plan as the command's: a remote backend is probed only when it is named and the
        // administrator allowed it, and that is what lets its probe's profile send the fixed
        // mini-task. The client's word is the name alone.
        let plan = match probe::plan(self.app.config(), Some(name)) {
            Ok(plan) => plan,
            Err(e) => return Ok(failed(e)),
        };
        let backend = match Backend::make(&self.app.loaded, name, None).and_then(|b| {
            b.ready()?;
            Ok(b)
        }) {
            Ok(backend) => backend,
            Err(e) => return Ok(failed(e)),
        };
        let stop = Stop::new();
        self.probes.recovered().push(Arc::clone(&stop));
        // What the client says on this connection while the probe runs: a stop request, or its end.
        let watcher = stream.try_clone().map(|mut reader| {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                loop {
                    match wire::read::<Request>(&mut reader) {
                        Ok(Request::StopProbe) => stop.signal(),
                        Ok(_) => {}
                        Err(_) => {
                            stop.signal();
                            return;
                        }
                    }
                }
            })
        });
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let ended = tokio::runtime::Handle::current().block_on(probe_backend(
            &self.app,
            &backend,
            plan.remote_named.is_some(),
            &stop,
            clock,
            Some(self.runtime.stepless()),
        ));
        self.probes.recovered().retain(|s| !Arc::ptr_eq(s, &stop));
        self.touch();
        // The watcher ends when the connection does (the caller shuts it down after the answer).
        drop(watcher);
        Ok(match ended {
            Ok(ended) => Reply::Probed {
                ended: Box::new(ended),
            },
            Err(e) => failed(e),
        })
    }

    /// A `toolchain grant`, `revoke` or `revoke --all`, run here (handoff 014d-5): the machine's
    /// permissions are written by this process, which is the user's, and the record of them by
    /// the daemon's own handle on the data directory it holds (REQ-PERS-014). The same code runs
    /// as in embedded mode ([`crate::commands::toolchain::apply`]), and what a task's tools are
    /// built from is read again after it, so that the next task sees the grant.
    ///
    /// **`revoke --all` stops the daemon first**, as `daemon stop` does (the tasks that run
    /// pause at their boundary, the line is listed), and the daemon ends after the answer: it
    /// runs its tasks under the permissions that the request removes, with the profile and the
    /// record, and it would otherwise go on without them. Where the platform has no permission to
    /// remove (Linux, macOS) nothing stops. The answer to a request sent once more under the
    /// same id is the first one's: nothing is applied twice. Returns the reply, and whether the
    /// daemon ends.
    fn toolchain(&self, id: RequestId, request: wire::ToolchainRequest) -> (Reply, bool) {
        self.touch();
        // One line for each arrival, under its id: a request sent again after a break arrives
        // twice under one id, and the log (and a test) can tell from a request sent twice by
        // mistake (`revoke --all` is never sent again, REQ-ARCH-004).
        tracing::info!(request_id = %id, request = request.name(), "a toolchain request arrived");
        let failed = |failure| Reply::ToolchainFailed { failure };
        if self.stopping.load(Ordering::SeqCst) {
            return (
                failed(ToolchainFailure::Unusable {
                    detail: crate::messages::daemon_unusable(&crate::messages::daemon_stopping()),
                }),
                false,
            );
        }
        let ends = matches!(request, wire::ToolchainRequest::RevokeAll)
            && self.app.container.ending().is_some();
        let stopped = ends.then(|| {
            let report = self.stop();
            wire::DaemonStopped {
                pid: std::process::id(),
                paused: report.paused,
                queued: report.queued,
                stalled: report.stalled,
            }
        });
        let result = self.toolchain_done.answer(id, || {
            crate::commands::toolchain::apply(&self.app, &request)
                .map(|answer| match answer {
                    wire::ToolchainAnswer::RevokedAll { outcome, .. } => {
                        wire::ToolchainAnswer::RevokedAll {
                            outcome,
                            stopped: stopped.clone(),
                        }
                    }
                    other => other,
                })
                .map_err(|e| toolchain_failure(&e))
        });
        self.touch();
        let reply = match result {
            Ok(answer) => Reply::Toolchain {
                answer: Box::new(answer),
            },
            Err(failure) => failed(failure),
        };
        (reply, ends)
    }

    /// What keeps the daemon from idling out, in words for its log: a client is connected, or a
    /// task is running, queued or waiting for the user (LIM-O13). `None` when it has nothing to do.
    fn busy_reason(&self) -> Option<&'static str> {
        if self.connections.counts().0 > 0 {
            return Some("a client is connected");
        }
        let runtime = &self.runtime;
        let busy = |state: &str| {
            runtime
                .persistence()
                .tasks_in_state(state)
                .map(|t| !t.is_empty())
                // A store that cannot be read is not a reason to leave tasks unserved.
                .unwrap_or(true)
        };
        if busy("running") {
            Some("a task is running")
        } else if busy("waiting_user") {
            Some("a task waits for the user")
        } else if busy("recovering") {
            Some("a task is recovering")
        } else if !self.transport.driver().waiting().is_empty()
            || !self.transport.driver().owned_tasks().is_empty()
        {
            Some("a task is in line or owned by the daemon")
        } else {
            None
        }
    }
}

/// The test seam of the daemon's wait for the store's lock (handoff 018g-3):
/// `MIMLYS_DAEMON_LOCK_WAIT_MS=<ms>`, **in a build with `debug_assertions` on only**, in place
/// of LIM-O3, so that a daemon that waits where it should not is still waiting when a test looks.
pub const LOCK_WAIT_ENV: &str = "MIMLYS_DAEMON_LOCK_WAIT_MS";

/// How long a daemon waits for a store that no daemon holds.
fn lock_wait() -> Duration {
    let seam = if cfg!(debug_assertions) {
        std::env::var(LOCK_WAIT_ENV)
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
    } else {
        None
    };
    Duration::from_millis(seam.unwrap_or(LIM_O3_LOCK_WAIT_MS))
}

/// Opens the daemon's app (external design §19.5; REQ-CLI-008). **A store that a daemon holds is
/// not waited for:** this process ends, naming it, so that no daemon is left waiting to take the
/// store after that one ends. A store that anything else holds is waited for, LIM-O3, as an
/// embedded command waits; a lock taken for an instant by a command that reads has no record of
/// a daemon behind it, and is tried again until it is free.
///
/// **The daemon records itself as soon as the store is its own,** before it recovers, builds its
/// runtime and binds its socket, so that another daemon, and a `daemon stop`, can tell whose the
/// lock is for all that time. Returns the record, `None` when it could not be made yet: [`serve`]
/// makes it then, and says why it cannot.
pub fn open_the_store(loaded: Loaded) -> Result<(App, Option<Handle>), AppError> {
    let run_dir = crate::registry::default_dir().ok();
    let wait = lock_wait();
    let mut record = None;
    let mut gave_up = false;
    hold_at_the_store("before");
    let app = App::open_by(loaded, None, None, Host::Daemon, |data_dir| {
        mimlys_persist::sqlite::open_unless(
            data_dir,
            wait,
            &mut |holder| {
                // A registry that cannot be read does not make the daemon give up: it waits for
                // the lock as it does for any holder it cannot tell is a daemon (LIM-O3).
                gave_up = matches!(
                    (&run_dir, holder),
                    (Some(run_dir), Some(holder))
                        if crate::daemon::holder::is_daemon(run_dir, data_dir, holder) == Some(true)
                );
                gave_up
            },
            &mut || {
                record = run_dir
                    .as_deref()
                    .and_then(|run_dir| record_early(run_dir, data_dir));
            },
        )
    });
    if gave_up {
        hold_at_the_store("gave-up");
    }
    Ok((app?, record))
}

/// The test seam of the daemon's way to the store (handoff 018g-3):
/// `MIMLYS_DAEMON_HOLD_AT_THE_STORE=<directory>` makes the daemon process, **in a build with
/// `debug_assertions` on only**, stop at a step: `before` it tries the store's lock, and once it
/// has `gave-up` the wait for a store that a daemon holds. It writes its process id to the file of
/// the step's name in the directory and goes on once the file `go-<step>` is there (at most
/// 60 s). A step whose `go-` file is there already is not stopped at.
pub const HOLD_AT_THE_STORE_ENV: &str = "MIMLYS_DAEMON_HOLD_AT_THE_STORE";

/// The test seam of a daemon's end (handoff 018g-3): `MIMLYS_DAEMON_HOLD_AT_THE_END=<directory>`
/// makes the daemon, **in a build with `debug_assertions` on only**, stop at a step of its end, as
/// [`HOLD_AT_THE_STORE_ENV`] does on its way to the store: `refusing` (it has decided to exit for
/// having nothing to do, and still accepts, to refuse), `listening` (it accepts no more, and its
/// socket and listener are there), `unlinked` (its socket is gone, its listener not yet closed),
/// `holding` (both gone, the store still its own, the requests taken not yet waited for),
/// `closed` (they are answered and the app closed, the store still its own), `released` (the
/// store's lock is free, the record still there), or in its place `kept` (the store could not be
/// released: it and the record stay until the process ends). `listening` and `unlinked` are
/// Unix's.
pub const HOLD_AT_THE_END_ENV: &str = "MIMLYS_DAEMON_HOLD_AT_THE_END";

/// The seam: see [`HOLD_AT_THE_END_ENV`].
fn hold_at_the_end(step: &str) {
    hold_at(HOLD_AT_THE_END_ENV, step);
}

/// The seam: see [`HOLD_AT_THE_STORE_ENV`].
fn hold_at_the_store(step: &str) {
    hold_at(HOLD_AT_THE_STORE_ENV, step);
}

/// Stops at `step` when the variable `env` names a directory (a debug build only).
pub(crate) fn hold_at(env: &str, step: &str) {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(dir) = std::env::var_os(env).filter(|v| !v.is_empty()) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let go = dir.join(format!("go-{step}"));
    if go.exists() {
        return;
    }
    // Written whole, so that a test never reads half a process id.
    let part = dir.join(format!("{step}.part"));
    if std::fs::write(&part, std::process::id().to_string()).is_err()
        || std::fs::rename(&part, dir.join(step)).is_err()
    {
        return;
    }
    let until = Instant::now() + HOLD_SEAM_WAIT;
    while !go.exists() && Instant::now() < until {
        std::thread::sleep(WAIT_POLL);
    }
}

/// How long [`hold_at`] waits at most: a test that does not go on ends by itself.
const HOLD_SEAM_WAIT: Duration = Duration::from_secs(60);

/// Where the daemon of `data_dir` is to be.
#[cfg(unix)]
fn socket_at(run_dir: &Path, data_dir: &Path) -> Option<PathBuf> {
    plat::socket_path(run_dir, data_dir).ok().flatten()
}

/// Where the daemon of `data_dir` is to be: its pipe's name.
#[cfg(windows)]
fn socket_at(_run_dir: &Path, data_dir: &Path) -> Option<PathBuf> {
    plat::pipe_name(data_dir).ok().flatten().map(PathBuf::from)
}

/// The daemon's record, made before its socket is bound: only in a directory that the daemon
/// would use (what [`bind`] checks), and only for an address it can have. Whatever is wrong is
/// left for [`serve`] to meet and say.
fn record_early(run_dir: &Path, data_dir: &Path) -> Option<Handle> {
    mimlys_exec::confine::create_private_dir(run_dir).ok()?;
    #[cfg(unix)]
    plat::check_directory(run_dir).ok()?;
    let socket = socket_at(run_dir, data_dir)?;
    register(run_dir, data_dir, &socket).ok()
}

/// Records this process in the registry as the daemon of `data_dir`.
fn register(run_dir: &Path, data_dir: &Path, socket: &Path) -> Result<Handle, String> {
    Registry::new(
        run_dir.to_path_buf(),
        Bounds::default(),
        Arc::new(SystemClock),
    )
    .register_daemon(DaemonEntry {
        v: crate::registry::DAEMON_ENTRY_VERSION,
        pid: std::process::id(),
        data_dir: data_dir.to_string_lossy().into_owned(),
        socket: socket.to_string_lossy().into_owned(),
        version: crate::daemon::wire::runtime_version().to_owned(),
        since: SystemClock.now(),
    })
}

/// What the daemon does when the process ends after a defect of mimlys (RFC 020, Amendment 1;
/// external design §20.1), before its lines go to standard error: **the socket is removed first**
/// (a client then finds no daemon, as for a daemon that ended; a pipe goes with the process on
/// Windows), and the panic's line and the second line are appended to the log, which standard
/// error does not reach (a daemon's is detached). The step takes no lock of the daemon's: the
/// log is opened again for the append, and a lock that another thread holds cannot hold it up.
/// **The two lines go to the log in one write** (handoff 020b-4): the daemon's own log writer
/// writes each of its lines whole, and a line of it that came between the two, or inside the
/// second, would leave a log that does not parse.
fn end_after_a_defect_removes(socket: &Path, data_dir: &Path) {
    let log = super::log::log_path(data_dir);
    mimlys_exec::panic_hook::set_at_end(ending_step(socket.to_owned(), move || {
        std::fs::OpenOptions::new().append(true).open(&log)
    }));
}

/// The step of [`end_after_a_defect_removes`], over how the log is opened (the test's is a writer
/// that records each call to `write`).
fn ending_step<W: std::io::Write>(
    socket: PathBuf,
    open_log: impl Fn() -> std::io::Result<W> + Send + Sync + 'static,
) -> impl Fn(&[String]) + Send + Sync + 'static {
    move |lines| {
        #[cfg(unix)]
        let _ = std::fs::remove_file(&socket);
        #[cfg(not(unix))]
        let _ = &socket;
        if let Ok(mut file) = open_log() {
            let _ = mimlys_exec::panic_hook::write_lines_whole(&mut file, lines);
        }
    }
}

/// Runs the daemon until it is stopped: opens nothing itself (the app holds the store's lock,
/// [`open_the_store`]), binds the socket, records itself in the registry if it has not yet,
/// serves, and ends by `stop`, by its idle time, or by a stop signal, each of which pauses what
/// runs first. It answers what it had taken, closes what it held, releases the store's lock and
/// takes its record away last: it is known as the store's holder for as long as it is one.
pub async fn serve(
    app: App,
    record: Option<Handle>,
    options: Options,
    ready: impl FnOnce(),
) -> Result<(), AppError> {
    let data_dir = app.data_dir.clone();
    let run_dir = app.registry_dir.clone().map_err(|detail| AppError::Io {
        detail,
        fault: Fault::Internal,
    })?;
    mimlys_exec::confine::create_private_dir(&run_dir).map_err(|e| AppError::Io {
        detail: format!(
            "cannot make the registry's directory {}: {}",
            run_dir.display(),
            e.kind()
        ),
        fault: Fault::Internal,
    })?;
    let (listener, path) = bind(&run_dir, &data_dir)?;
    end_after_a_defect_removes(&path, &data_dir);
    let started_at = SystemClock.now();
    let registered = match record {
        Some(record) => record,
        None => register(&run_dir, &data_dir, &path).map_err(|detail| AppError::Io {
            detail: format!("the daemon cannot be recorded in the registry: {detail}"),
            fault: Fault::Internal,
        })?,
    };
    let runtime = Arc::clone(app.runtime()?);
    let transport = InProcess::with_line(Arc::clone(&runtime));
    transport.start_driving();
    // **What the start found `running` and left as it is** (a record of theirs holds a word a newer
    // release wrote) holds no place either (handoff 018b-12, item 3): no step runs it.
    transport
        .driver()
        .leave_as_is(&app.left_as_is.iter().map(|l| l.task_id).collect::<Vec<_>>());
    // (That comes first: the tasks driven next are placed by what LIM-X1 counts.)
    // **Every task the start's recovery set running is driven** (handoff 018b-11; external design
    // §19, `recovery.auto_resume`), in the order the recovery found them, before any client is
    // served: each takes the place or waits in line, and its step runs. Without it nothing would
    // step such a task, and it would hold the place for the daemon's life.
    transport.drive_recovered(
        &Session {
            id: format!("pid:{}", std::process::id()),
            os_user: os_user(),
        },
        &app.recovered.iter().map(|r| r.task_id).collect::<Vec<_>>(),
    );
    let served = Arc::new(Served {
        config_hash: wire::config_hash(app.loaded.path.as_deref()),
        runtime,
        app,
        transport,
        socket: path.clone(),
        started: Instant::now(),
        started_at: started_at.to_rfc3339(),
        options,
        connections: Connections::default(),
        in_flight: InFlight::default(),
        stopping: AtomicBool::new(false),
        last_activity: Mutex::new(Instant::now()),
        seen: (Mutex::new(0), Condvar::new()),
        shutdown: tokio::sync::Notify::new(),
        stopped: Mutex::new(None),
        probes: Mutex::new(Vec::new()),
        toolchain_done: RememberedToolchain::default(),
        cut_answer: Mutex::new(
            std::env::var(crate::daemon::transport::CUT_ANSWER_ENV)
                .ok()
                .filter(|_| cfg!(debug_assertions)),
        ),
    });
    // What the driver's host says changed reaches every subscriber.
    {
        let served = Arc::clone(&served);
        let changes = served.transport.changes();
        tokio::spawn(async move {
            loop {
                changes.notified().await;
                let (lock, changed) = &served.seen;
                *lock.recovered() += 1;
                changed.notify_all();
            }
        });
    }
    // The idle watch.
    if let Some(idle) = served.options.idle {
        let served = Arc::clone(&served);
        tokio::spawn(async move {
            let tick = (idle / 4).clamp(Duration::from_millis(50), Duration::from_secs(5));
            // Said once each time the idle time passes with something to do: the log's line is
            // the state a reader (and a test) waits for, rather than a time chosen to be long
            // enough (handoff 014d, item 0).
            let mut said_busy = false;
            let quiet = |served: &Served| served.last_activity.recovered().elapsed() >= idle;
            loop {
                tokio::time::sleep(tick).await;
                mimlys_core::debug_seam::panic_at("daemon_idle_watch");
                if !quiet(&served) {
                    said_busy = false;
                    continue;
                }
                match served.busy_reason() {
                    None => {
                        // A client that came since is served.
                        if !served
                            .connections
                            .end_if_none(&served.stopping, || quiet(&served))
                        {
                            continue;
                        }
                        tracing::info!(
                            idle_secs = idle.as_secs(),
                            "the daemon has had nothing to do for its idle time and exits"
                        );
                        let _ = tokio::task::spawn_blocking(|| hold_at_the_end("refusing")).await;
                        served.shutdown.notify_one();
                        return;
                    }
                    Some(why) if !said_busy => {
                        said_busy = true;
                        tracing::info!(
                            idle_secs = idle.as_secs(),
                            why,
                            "the daemon is past its idle time and stays: it has something to do"
                        );
                    }
                    Some(_) => {}
                }
            }
        });
    }
    // A stop signal pauses what runs, as `stop` does, and ends the daemon.
    if let Ok(mut signals) = crate::follow::StopSignals::new(true) {
        let served = Arc::clone(&served);
        tokio::spawn(async move {
            if signals.recv().await.is_ok() {
                tracing::info!("the daemon was asked to stop by a signal");
                let for_stop = Arc::clone(&served);
                let _ = tokio::task::spawn_blocking(move || for_stop.stop()).await;
                served.shutdown.notify_one();
            }
        });
    }
    tracing::info!(
        pid = std::process::id(),
        socket = %path.display(),
        "the daemon serves {}",
        data_dir.display()
    );
    // Listening and recorded: whoever started the daemon may now reach it.
    ready();
    #[cfg(unix)]
    {
        let listener = accept_until_stopped(&served, listener).await;
        hold_at_the_end("listening");
        // **The socket goes before the listener closes** (external design §19.5, "A daemon met
        // while it ends"): a client that the closing drops finds no socket, and knows that the
        // daemon ended and did not refuse it. (A pipe goes with the process.)
        let _ = std::fs::remove_file(&path);
        hold_at_the_end("unlinked");
        drop(listener);
    }
    #[cfg(windows)]
    accept_until_stopped(&served, listener).await;
    hold_at_the_end("holding");
    // **Nothing is given up under a request** (§19.5): what the daemon took before it was told to
    // stop is applied and answered first.
    let answered = {
        let served = Arc::clone(&served);
        tokio::task::spawn_blocking(move || served.in_flight.wait_for_none(answer_wait()))
            .await
            .unwrap_or(false)
    };
    let closed = served.app.close();
    hold_at_the_end("closed");
    // **The store goes first, and the record last** (§19.5): while the store is this daemon's, it
    // is known for a daemon's. The release is said outright: threads that outlive this function
    // share the app, and its lock would otherwise go only with the process.
    let released = answered
        && match served.app.release_store() {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!("the store could not be released before the daemon's end: {e}");
                false
            }
        };
    if released {
        hold_at_the_end("released");
        drop(registered);
    } else {
        if !answered {
            tracing::warn!(
                "a request is still being handled: the daemon ends without releasing the store first"
            );
        }
        // The process's end releases both, the store and the record's own lock: the record is not
        // taken away while the store is held. What is left of it is a stale one.
        std::mem::forget(registered);
        hold_at_the_end("kept");
    }
    tracing::info!("the daemon has ended");
    closed
}

/// The test seam of the daemon's wait for the requests it still handles (handoff 018g-4):
/// `MIMLYS_DAEMON_ANSWER_WAIT_MS=<ms>`, **in a build with `debug_assertions` on only**, in place
/// of LIM-O1.
pub const ANSWER_WAIT_ENV: &str = "MIMLYS_DAEMON_ANSWER_WAIT_MS";

/// How long a daemon that ends waits for the requests it still handles: LIM-O1, as for a stop
/// signal.
fn answer_wait() -> Duration {
    let seam = if cfg!(debug_assertions) {
        std::env::var(ANSWER_WAIT_ENV)
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
    } else {
        None
    };
    Duration::from_millis(seam.unwrap_or(LIM_O1_STOP_MS.unsigned_abs()))
}

/// The test seam of an answer that is not written yet (handoff 018g-4):
/// `MIMLYS_DAEMON_HOLD_THE_ANSWER=<directory>` makes the daemon, **in a build with
/// `debug_assertions` on only**, stop once it has applied a control request that changes state and
/// before it answers, as [`HOLD_AT_THE_STORE_ENV`] stops: the step is the request's name.
pub const HOLD_THE_ANSWER_ENV: &str = "MIMLYS_DAEMON_HOLD_THE_ANSWER";

/// The seam: see [`HOLD_THE_ANSWER_ENV`].
fn hold_the_answer(request: &str) {
    hold_at(HOLD_THE_ANSWER_ENV, request);
}

/// The test seam of handoff 018g: `MIMLYS_HOLD_BEFORE_SOCKET_RENAME=<file>` holds the daemon, in
/// a build with `debug_assertions` on only (as `MIMLYS_RUN_DIR` is; nothing in a release build),
/// once its socket is bound under its temporary name and its mode set, and before it is renamed.
/// The daemon writes the file the variable names and goes on when that file is removed, so that a
/// test looks while the window is open and judges by state, not by a delay.
pub const HOLD_BEFORE_SOCKET_RENAME_ENV: &str = "MIMLYS_HOLD_BEFORE_SOCKET_RENAME";

/// How long the seam waits at most: a test that never removes the file ends by itself.
#[cfg(unix)]
const SEAM_WAIT: Duration = Duration::from_secs(60);

/// The seam: see [`HOLD_BEFORE_SOCKET_RENAME_ENV`].
#[cfg(unix)]
fn hold_before_socket_rename() {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(marker) = std::env::var_os(HOLD_BEFORE_SOCKET_RENAME_ENV).filter(|v| !v.is_empty())
    else {
        return;
    };
    let marker = PathBuf::from(marker);
    if std::fs::write(&marker, b"held").is_err() {
        return;
    }
    let until = Instant::now() + SEAM_WAIT;
    while marker.exists() && Instant::now() < until {
        std::thread::sleep(WAIT_POLL);
    }
}

/// Makes the daemon's listener: the socket, in the registry's directory, mode 0600, after the
/// directory is checked (Unix); and its path. The socket appears at that path whole (external
/// design §19.5): it is bound under a temporary name beside it, and renamed once its mode is set
/// ([`place_socket`]).
#[cfg(unix)]
fn bind(
    run_dir: &std::path::Path,
    data_dir: &std::path::Path,
) -> Result<(tokio::net::UnixListener, PathBuf), AppError> {
    plat::check_directory(run_dir).map_err(socket_fault)?;
    let path = plat::socket_path(run_dir, data_dir)
        .map_err(socket_fault)?
        .ok_or_else(|| AppError::Io {
            detail: "the data directory is not there".to_owned(),
            fault: Fault::Internal,
        })?;
    let temporary = plat::temporary_path(&path);
    // The store's lock is ours: no daemon of this store lives, and what is at the socket's path,
    // or at the name it is bound under, is what a daemon that was killed left.
    for left in [&path, &temporary] {
        if std::fs::symlink_metadata(left).is_ok() {
            std::fs::remove_file(left).map_err(|e| AppError::Io {
                detail: format!(
                    "cannot remove the stale socket {}: {}",
                    left.display(),
                    e.kind()
                ),
                fault: Fault::Internal,
            })?;
        }
    }
    match place_socket(&temporary, &path) {
        Ok(listener) => Ok((listener, path)),
        Err(error) => {
            // Whichever step failed, nothing is left under the temporary name.
            let _ = std::fs::remove_file(&temporary);
            Err(error)
        }
    }
}

/// Binds the socket at `temporary`, gives it its mode, checks it, and renames it to `path`, so that
/// no client meets it at `path` in another mode. A Unix socket stays bound to its file when the
/// file is renamed. The error names the step that failed.
#[cfg(unix)]
fn place_socket(
    temporary: &std::path::Path,
    path: &std::path::Path,
) -> Result<tokio::net::UnixListener, AppError> {
    use std::os::unix::fs::PermissionsExt;
    let step = |detail: String| AppError::Io {
        detail,
        fault: Fault::Internal,
    };
    let listener = tokio::net::UnixListener::bind(temporary).map_err(|e| {
        step(format!(
            "cannot bind the socket {}: {}",
            temporary.display(),
            e.kind()
        ))
    })?;
    std::fs::set_permissions(
        temporary,
        std::fs::Permissions::from_mode(plat::SOCKET_MODE),
    )
    .map_err(|e| {
        step(format!(
            "cannot set the mode of {}: {}",
            temporary.display(),
            e.kind()
        ))
    })?;
    plat::check_socket_file(temporary).map_err(socket_fault)?;
    hold_before_socket_rename();
    let not_renamed = |why: String| {
        step(format!(
            "cannot rename the socket {} to {}: {why}",
            temporary.display(),
            path.display()
        ))
    };
    // A bind at `path` would fail on a name that holds something; a rename replaces it. What
    // appeared there since the stale socket was removed is no daemon's of this store (the lock is
    // ours) and is not taken away: the name is looked at again, just before the rename.
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) => return Err(not_renamed("something is already there".to_owned())),
        Err(e) => return Err(not_renamed(e.kind().to_string())),
    }
    std::fs::rename(temporary, path).map_err(|e| not_renamed(e.kind().to_string()))?;
    Ok(listener)
}

/// What the daemon's own check of its registry directory or its socket's file says when it
/// fails: a place that mimlys refuses on purpose is `denied`, `untrusted_place` (recognized by the
/// type of the refusal); a path past the system's limit is `invalid_request`, whose remedy is the
/// person's (a shorter runtime directory: no tail of an `internal` error, handoff 018a-5); a
/// failure of the system is the daemon process's own failure, `internal` (handoff 018a-4).
#[cfg(unix)]
fn socket_fault(error: plat::SocketError) -> AppError {
    if let Some(path) = error.refused_place() {
        return AppError::untrusted(&mimlys_exec::confine::UntrustedPlace {
            path: path.to_owned(),
            detail: error.to_string(),
        });
    }
    let fault = match error {
        plat::SocketError::PathTooLong { .. } => Fault::InvalidRequest,
        _ => Fault::Internal,
    };
    AppError::Io {
        detail: error.to_string(),
        fault,
    }
}

/// Makes the daemon's listener: its pipe, created as the first instance of its name with a DACL
/// for the user's SID alone (Windows); and its name. A pipe that something else already holds is
/// not the daemon's to take, and the daemon says so.
#[cfg(windows)]
fn bind(
    _run_dir: &std::path::Path,
    data_dir: &std::path::Path,
) -> Result<(mimlys_exec::daemon_pipe::PipeListener, PathBuf), AppError> {
    let io = |e: &dyn std::fmt::Display| AppError::Io {
        detail: e.to_string(),
        fault: Fault::Internal,
    };
    let name = plat::pipe_name(data_dir)
        .map_err(|e| io(&e))?
        .ok_or_else(|| AppError::Io {
            detail: "the data directory is not there".to_owned(),
            fault: Fault::Internal,
        })?;
    let sid = plat::own_sid().map_err(|e| io(&e))?;
    let listener = mimlys_exec::daemon_pipe::PipeListener::bind(&name, &sid).map_err(|e| {
        AppError::Io {
            detail: format!(
                "cannot create the pipe {name}: {e} (the name is held by a process that is not this daemon, or the system refused)"
            ), fault: Fault::Internal,
        }
    })?;
    Ok((listener, PathBuf::from(name)))
}

/// Starts the thread of one connection that was admitted: the runtime's verbs reach the executor
/// (a server is started, a cancel waits), so it runs inside the daemon's own; a defect in the
/// handling of one request ends that connection, and never the daemon, which owns every client's
/// tasks.
fn start_connection(served: &Arc<Served>, stream: plat::Stream, peer: Peer) {
    let served = Arc::clone(served);
    let executor = tokio::runtime::Handle::current();
    let spawned = std::thread::Builder::new()
        .name("daemon-connection".into())
        .spawn(move || {
            let _inside = executor.enter();
            let mut stream = stream;
            let ended = mimlys_core::guard::contain(|| served.connection(&mut stream, peer));
            match ended {
                Ok(Err(e)) => {
                    tracing::debug!(pid = ?peer.pid, "connection ended: {e}");
                }
                Ok(Ok(())) => {}
                Err(panicked) => {
                    tracing::error!(
                        pid = ?peer.pid,
                        panic_message = %mimlys_core::panic_text::bounded_message(&panicked.message, None),
                        "a request panicked; its connection was closed"
                    );
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!("a thread for a client could not be started: {e}");
    }
}

/// Serves the clients that connect, until the daemon is stopped. The listener comes back, still
/// open: the caller removes the socket before it closes it.
#[cfg(unix)]
async fn accept_until_stopped(
    served: &Arc<Served>,
    listener: tokio::net::UnixListener,
) -> tokio::net::UnixListener {
    loop {
        tokio::select! {
            () = served.shutdown.notified() => break,
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else { continue };
                // Another user's process is refused before anything is sent or read; so is a
                // peer whose credentials cannot be read.
                let peer = match stream.peer_cred() {
                    Ok(cred) => match Peer::admit(&cred) {
                        Ok(peer) => peer,
                        Err(e) => {
                            tracing::warn!("{e}");
                            continue;
                        }
                    },
                    // A client that closed already: on macOS its credentials are not given
                    // then, and there is nobody to serve (external design §19.5).
                    Err(e) if plat::is_peer_gone_before_its_credentials(&e) => {
                        tracing::debug!("a client closed before it could be checked");
                        continue;
                    }
                    Err(e) => {
                        tracing::warn!("the credentials of a client could not be read ({e}): refused");
                        continue;
                    }
                };
                let Ok(stream) = stream.into_std() else { continue };
                if plat::set_nonblocking(&stream, false).is_err() {
                    continue;
                }
                start_connection(served, stream, peer);
            }
        }
    }
    listener
}

/// Serves the clients that connect, until the daemon is stopped: a thread accepts (a blocking
/// wait, which the stopper ends), and each client is checked, as on Unix, before anything is sent
/// or read.
#[cfg(windows)]
async fn accept_until_stopped(
    served: &Arc<Served>,
    listener: mimlys_exec::daemon_pipe::PipeListener,
) {
    let stopper = listener.stopper();
    let acceptor = {
        let served = Arc::clone(served);
        let executor = tokio::runtime::Handle::current();
        std::thread::Builder::new()
            .name("daemon-accept".into())
            .spawn(move || {
                let _inside = executor.enter();
                loop {
                    match listener.accept() {
                        Ok(stream) => match Peer::admit(&stream) {
                            Ok(peer) => start_connection(&served, stream, peer),
                            Err(e) => tracing::warn!("{e}"),
                        },
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => return,
                        Err(e) => {
                            tracing::warn!("the pipe could not accept a client ({e})");
                            std::thread::sleep(WAIT_POLL);
                        }
                    }
                }
            })
    };
    served.shutdown.notified().await;
    stopper.stop();
    if let Ok(acceptor) = acceptor {
        let _ = tokio::task::spawn_blocking(move || acceptor.join()).await;
    }
}

#[cfg(test)]
mod tests;
