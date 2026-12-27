//! `mimlys daemon start | stop | restart | status` (RFC 014, Amendment 1, item 10; external design
//! §19.5; REQ-CLI-008): the lifecycle of the daemon, as the user sees it.
//!
//! - **`start`** detaches: the process it starts leads a session of its own, has its standard
//!   streams closed once it listens, and is waited for until it answers a hello (LIM-O23), or
//!   fails with the reason it gave. `--foreground` keeps it attached, for a service manager or a
//!   test.
//! - **`stop`** pauses the running tasks at their boundary, lists them and how to resume them,
//!   and ends the daemon. It resumes nothing. It says the daemon stopped only when the store's
//!   lock is free ([`stop_wait`]).
//! - **`restart`** is a stop, a start, and the resumption of exactly the tasks the stop paused.
//! - **`status`** says what the daemon is, and, on request, the tail of its log. It looks once and
//!   waits for nothing ([`look_once`]).

mod stop_wait;

use crate::app::{AppError, Component, Fault};
use crate::client::daemon_lost;
use crate::config::Loaded;
use crate::daemon::connect::{self, Daemon, Reach};
use crate::daemon::holder::{self, Held};
use crate::daemon::plat;
use crate::daemon::wire::{self, DaemonStatus, Reply, Request};
use crate::messages;
use crate::output::Output;
use crate::readiness::{DaemonDiffers, Difference};
use mimlys_core::api::{Envelope, Outcome, Reply as ControlReply, Request as Control};
use mimlys_core::ids::{RequestId, SystemIds, TaskId};
use mimlys_core::limits::{
    LIM_O14_DAEMON_CONNECT_MS, LIM_O23_DAEMON_START_MS, LIM_O24_DAEMON_STOP_MS,
};
use mimlys_core::runtime::Session;
use serde_json::json;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How often a wait for the daemon looks again.
const POLL: Duration = Duration::from_millis(50);

/// A failure of this machine or of mimlys that nobody can fix by restarting a daemon: `internal`.
/// What the daemon process itself fails at is this (a socket that cannot be bound, a registry that
/// cannot be written).
fn io(detail: impl Into<String>) -> AppError {
    AppError::Io {
        detail: detail.into(),
        fault: Fault::Internal,
    }
}

/// A daemon that this client cannot use: `unavailable`, `component: "daemon"`, the message naming
/// `mimlys daemon restart` or `mimlys daemon status` (handoff 018a-4).
fn unusable<S: AsRef<str>>(detail: S) -> AppError {
    AppError::daemon_unusable(detail)
}

/// The registry's directory and the data directory a command is about.
pub fn places(loaded: &Loaded) -> Result<(PathBuf, PathBuf), AppError> {
    let run_dir = crate::registry::default_dir().map_err(|reason| {
        io(format!(
            "the registry of the user's runtimes cannot be found: {reason}"
        ))
    })?;
    Ok((run_dir, loaded.config.data_dir()?))
}

/// What a command says when the daemon it looks for is gone and left its socket (external design
/// §19.5: `daemon not running`, once per command).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    /// Nothing: the command has looked before, and said it then.
    Quiet,
    /// `daemon not running`.
    Say,
    /// That, and what a command that runs tasks does next: it runs embedded.
    SayRunsEmbedded,
}

/// Looks for the daemon, and says what `gone` asks when there is a dead one's socket. Nothing is
/// removed here: this command holds no lock (external design §19.5).
pub fn find(loaded: &Loaded, gone: Gone) -> Result<Option<Box<Daemon>>, AppError> {
    let (run_dir, data_dir) = places(loaded)?;
    let reached = connect::reach(&run_dir, &data_dir, loaded).map_err(AppError::from)?;
    Ok(daemon_in(reached, gone))
}

/// The daemon of what a look came to, saying what `gone` asks of a dead one's socket.
fn daemon_in(reached: Reach, gone: Gone) -> Option<Box<Daemon>> {
    match reached {
        Reach::Daemon(daemon) => Some(daemon),
        Reach::Dead => {
            match gone {
                Gone::Quiet => {}
                Gone::Say => crate::output::diag(messages::DAEMON_NOT_RUNNING),
                Gone::SayRunsEmbedded => {
                    crate::output::diag(messages::DAEMON_NOT_RUNNING_RUNS_EMBEDDED);
                }
            }
            None
        }
        Reach::None | Reach::Unready => None,
    }
}

/// The looks that fail while a command waits out a daemon (§19.5, "A daemon met while it ends").
/// A look can meet that daemon as it closes, and on Windows nothing then tells it from a refusal:
/// a pipe has no file whose removal says that its daemon ended. Such a failure is not the answer.
/// It is looked at again while a daemon holds the store, and once more after the store is seen
/// with none, so that what fails for good is said as soon as no daemon is there to be leaving.
#[derive(Default)]
struct Failing {
    /// The last look failed, with no daemon holding the store.
    without_a_daemon: bool,
}

impl Failing {
    /// Whether to look again after a look that failed, `held` being whose the store then is. A
    /// holder that cannot be told is waited on as a daemon is (§19.5, "A holder that cannot be
    /// told is not taken for something else"): it may be the daemon that is ending.
    fn look_again(&mut self, held: Held) -> bool {
        let daemon = matches!(held, Held::Daemon(_) | Held::Unknown(_));
        let again = daemon || !self.without_a_daemon;
        self.without_a_daemon = !daemon;
        again
    }

    /// A look came to something: a later failure is a new one.
    fn answered(&mut self) {
        self.without_a_daemon = false;
    }
}

/// Whether a command that acts waits before it takes what it found for an answer (external design
/// §19.5, "A daemon met while it ends"): for a daemon that refuses because it is ending (`ending`;
/// one that answers otherwise is not waited for); and with no daemon answering while a daemon
/// holds the store, as one does that has removed its socket and not yet released the store, and
/// one that is starting. A holder that cannot be told is waited for as a daemon is: it is not
/// taken for no daemon (§19.5, "A holder that cannot be told is not taken for something else");
/// only a holder that was read, and is none, is not waited for.
fn waits(ending: Option<bool>, held: impl FnOnce() -> Held) -> bool {
    match ending {
        Some(ending) => ending,
        None => matches!(held(), Held::Daemon(_) | Held::Unknown(_)),
    }
}

/// [`find`], for a command that goes on without a daemon, past a daemon that is met while it ends
/// (§19.5). It waits, saying so once, until the daemon is gone and the store free, or a daemon
/// answers, and no longer than a stop waits (LIM-O23): what is found then is the caller's to say,
/// a refusal included. Nothing of the command's request has been sent when it waits.
pub fn find_past_an_ending_one(
    loaded: &Loaded,
    gone: Gone,
) -> Result<Option<Box<Daemon>>, AppError> {
    let (run_dir, data_dir) = places(loaded)?;
    let found = find(loaded, gone)?;
    let until = Instant::now() + stop_wait_limit();
    let mut said = false;
    wait_out(
        found,
        || {
            connect::reach(&run_dir, &data_dir, loaded)
                .map(|reached| daemon_in(reached, Gone::Quiet))
        },
        || holder::who_holds(&run_dir, &data_dir),
        |daemon| is_ending(daemon),
        || {
            if Instant::now() >= until {
                return false;
            }
            if !said {
                said = true;
                crate::output::diag(messages::DAEMON_WAITED_FOR);
            }
            std::thread::sleep(POLL);
            true
        },
    )
    .map_err(AppError::from)
}

/// The wait of [`find_past_an_ending_one`], over what it looks at (the tests give their own).
/// `found` is what the first look found; `pause` lets a moment pass, and says `false` once the
/// bound is reached. A look that fails during the wait is looked at again ([`Failing`]), unless
/// mimlys refused on purpose; at the bound, it is the answer.
fn wait_out<D>(
    mut found: Option<D>,
    mut look: impl FnMut() -> Result<Option<D>, connect::ReachError>,
    mut held: impl FnMut() -> Held,
    ending: impl Fn(&D) -> bool,
    mut pause: impl FnMut() -> bool,
) -> Result<Option<D>, connect::ReachError> {
    let mut failing = Failing::default();
    let mut failed = None;
    while (failed.is_some() || waits(found.as_ref().map(&ending), &mut held)) && pause() {
        match look() {
            Ok(next) => {
                found = next;
                failed = None;
                failing.answered();
            }
            Err(e) if !e.is_refusal() && failing.look_again(held()) => failed = Some(e),
            Err(e) => return Err(e),
        }
    }
    match failed {
        Some(e) => Err(e),
        None => Ok(found),
    }
}

/// Sends one control request over a greeted connection and reads its answer, passing the notices
/// the daemon sends before it to `notice`. `shows` names what shows whether it took effect, said
/// when the daemon goes away under it (§19.5).
pub fn control_once(
    daemon: &mut Daemon,
    envelope: Envelope,
    notice: &dyn Fn(mimlys_core::api::Notice),
    shows: &str,
) -> Result<mimlys_core::api::Response, AppError> {
    let lost = |sent: bool, detail: &str| AppError::Runtime(daemon_lost(sent, detail, shows));
    crate::daemon::transport::write_request(
        &mut daemon.stream,
        &Request::Control {
            envelope: Box::new(envelope),
        },
    )
    .map_err(|broken| lost(broken.sent, &broken.detail))?;
    loop {
        match wire::read::<Reply>(&mut daemon.stream).map_err(|e| lost(true, &e.to_string()))? {
            Reply::Notice { notice: n } => notice(n),
            Reply::Control { answer } => return Ok(*answer),
            Reply::Refused { refusal } => return Err(refusal.error()),
            other => {
                return Err(unusable(format!(
                    "the daemon answered {other:?}, not a response"
                )));
            }
        }
    }
}

/// The daemon of `mimlys daemon start --foreground`: the one process that serves. With
/// `detached` (the process `start` made) it leads a session of its own and closes its standard
/// streams once it listens.
pub async fn serve_here(loaded: Loaded, detached: bool) -> Result<(), AppError> {
    // A new session: closing the terminal does not end the daemon. The process was made with
    // no group of its own, so this succeeds. (On Windows `start` made it with no console and in a
    // process group of its own: there is nothing to do here.)
    #[cfg(unix)]
    if detached {
        let _ = rustix::process::setsid();
    }
    // The seam of a start that fails (a debug build only): the daemon ends at once, saying why.
    if cfg!(debug_assertions)
        && let Ok(why) = std::env::var(START_FAILS_ENV)
    {
        // With the kind the process is to say (`MIMLYS_DAEMON_START_FAILS_AS`); none: `internal`;
        // `silent`: it ends without saying anything.
        return Err(match std::env::var(START_FAILS_AS_ENV).as_deref() {
            Ok("silent") => std::process::exit(3),
            Ok("invalid_request") => AppError::Io {
                detail: why,
                fault: Fault::InvalidRequest,
            },
            Ok("denied") => AppError::untrusted(&mimlys_exec::confine::UntrustedPlace {
                path: PathBuf::from("a-place-the-daemon-refuses"),
                detail: why,
            }),
            Ok("unavailable") => AppError::Io {
                detail: why,
                fault: Fault::Unavailable(crate::app::Component::ModelBackend),
            },
            _ => io(why),
        });
    }
    // The tool servers this daemon starts are marked as its own tree (Windows).
    #[cfg(windows)]
    crate::daemon::marks::enable();
    let data_dir = loaded.config.data_dir()?;
    let log_path = crate::daemon::log::log_path(&data_dir);
    mimlys_exec::confine::create_private_dir(&data_dir)
        .map_err(|e| io(format!("cannot create the data directory: {}", e.kind())))?;
    let log = std::sync::Arc::new(
        crate::daemon::log::RotatingLog::open(&log_path)
            .map_err(|e| io(format!("cannot open the daemon's log: {}", e.kind())))?,
    );
    crate::logging::init_daemon(&loaded.config.logging, &loaded.secrets, log);
    let idle = crate::daemon::server::idle_in_force(loaded.config.runtime.daemon_idle.duration());
    wait_for_the_store_seam(&data_dir);
    let (app, record) = crate::daemon::server::open_the_store(loaded)?;
    crate::daemon::server::serve(
        app,
        record,
        crate::daemon::server::Options {
            idle,
            log: log_path,
        },
        move || {
            if detached {
                close_standard_streams();
            }
        },
    )
    .await
}

/// The test seam of a daemon that waits for the store (handoff 018g-2):
/// `MIMLYS_DAEMON_WAITS_FOR_THE_STORE=<file>` makes the daemon process, **in a build with
/// `debug_assertions` on only**, write the file and then wait, before it opens the store, until
/// the store's lock is free (at most 60 s): the loser of two starts, which waits LIM-O3 for the
/// lock, made to wait as long as a test needs.
pub const WAITS_FOR_THE_STORE_ENV: &str = "MIMLYS_DAEMON_WAITS_FOR_THE_STORE";

/// The seam: see [`WAITS_FOR_THE_STORE_ENV`].
fn wait_for_the_store_seam(data_dir: &std::path::Path) {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(marker) = std::env::var_os(WAITS_FOR_THE_STORE_ENV).filter(|v| !v.is_empty()) else {
        return;
    };
    if std::fs::write(marker, b"waiting").is_err() {
        return;
    }
    let begun = Instant::now();
    while mimlys_persist::lock_state(data_dir) != mimlys_persist::LockState::Free
        && begun.elapsed() < SEAM_WAIT
    {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// How long a seam of this module waits at most: a test that does not go on ends by itself.
const SEAM_WAIT: Duration = Duration::from_secs(60);

/// Points the standard streams at `NUL`: the daemon has no terminal and writes nothing to one. Its
/// log is a file.
#[cfg(windows)]
fn close_standard_streams() {
    let _ = mimlys_exec::daemon_pipe::detach_standard_streams();
}

/// Points the standard streams at `/dev/null`: the daemon has no terminal and writes nothing to
/// one. Its log is a file.
#[cfg(unix)]
fn close_standard_streams() {
    let Ok(null) = rustix::fs::open(
        "/dev/null",
        rustix::fs::OFlags::RDWR,
        rustix::fs::Mode::empty(),
    ) else {
        return;
    };
    let _ = rustix::stdio::dup2_stdin(&null);
    let _ = rustix::stdio::dup2_stdout(&null);
    let _ = rustix::stdio::dup2_stderr(&null);
}

/// `daemon start`: the daemon, detached, or already running.
pub fn start(loaded: &Loaded, out: &Output) -> Result<(), AppError> {
    start_with(loaded, out, true, Gone::Say)
}

/// The process `start` made, and the threads that read what it says until it listens (so that a
/// start that fails says why): **its standard output, where it writes its error as a JSON
/// document** (`--json`: `{"error": {kind, message, detail}}`, the one document every command's
/// error is, so that its kind is a field and never read from its words; handoff 018a-5), and its
/// standard error, whose words are all there is of a process that ended without saying a kind.
struct Spawned {
    child: std::process::Child,
    /// Its standard error.
    reader: std::thread::JoinHandle<String>,
    /// Its standard output.
    document: std::thread::JoinHandle<String>,
}

/// Reads a stream to its end, on a thread of its own.
fn read_to_end<R: std::io::Read + Send + 'static>(
    stream: Option<R>,
) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut stream) = stream {
            let _ = std::io::Read::read_to_string(&mut stream, &mut text);
        }
        text
    })
}

/// Starts the process that will be the daemon: this program with `--json daemon start --foreground
/// --detached`, in this process's environment (a daemon started by a client has that client's, and
/// so its secrets, external design §19.5), detached from the terminal.
fn spawn_daemon(loaded: &Loaded) -> Result<Spawned, AppError> {
    let mut command = std::process::Command::new(
        std::env::current_exe()
            .map_err(|e| io(format!("cannot find this program: {}", e.kind())))?,
    );
    // The daemon is given its three standard streams and nothing else of this process's.
    #[cfg(windows)]
    mimlys_exec::daemon_pipe::keep_standard_handles_from_children();
    command.args(["--json", "daemon", "start", "--foreground", "--detached"]);
    if let Some(path) = &loaded.path {
        command.arg("--config").arg(path);
    }
    detach(&mut command);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| io(format!("cannot start the daemon: {}", e.kind())))?;
    let reader = read_to_end(child.stderr.take());
    let document = read_to_end(child.stdout.take());
    Ok(Spawned {
        child,
        reader,
        document,
    })
}

/// The error a process said as its document (`{"error": {kind, message, detail}}`, the last line
/// of its standard output that is one): its words, and the kind it gave with the component and the
/// keys of its detail. `None` when it said none, or a kind this release does not know.
fn said_by_process(document: &str) -> Option<(String, crate::app::Said)> {
    let value = document
        .lines()
        .rev()
        .find_map(|line| serde_json::from_str::<serde_json::Value>(line.trim()).ok())?;
    let error = value.get("error")?;
    let kind = error.get("kind")?.as_str()?;
    mimlys_core::runtime::known_error_kind(kind)?;
    let message = error.get("message")?.as_str()?.to_owned();
    let mut keys = error
        .get("detail")
        .and_then(serde_json::Value::as_object)
        .cloned()
        .unwrap_or_default();
    let component = keys
        .remove("component")
        .and_then(|c| c.as_str().map(str::to_owned));
    Some((
        message,
        crate::app::Said {
            kind: Some(kind.to_owned()),
            component,
            keys: (!keys.is_empty()).then_some(keys),
        },
    ))
}

/// How a process that was started ended, when it did not become the daemon.
struct Ended {
    /// What the user is told, when the command fails for it.
    error: AppError,
    /// It ended because the store was another's ([`lost_the_store`]): the daemon did not fail
    /// to start, and whoever holds the store is looked for (external design §19.5).
    lost_the_store: bool,
}

/// Whether a process that said this lost the store's lock to another: the refusal that names the
/// holder's process (`conflict` with `holder_pid`), which every writer is refused with.
fn lost_the_store(said: &crate::app::Said) -> bool {
    said.kind.as_deref() == Some("conflict")
        && said
            .keys
            .as_ref()
            .is_some_and(|keys| keys.contains_key("holder_pid"))
}

impl Spawned {
    /// Why the process ended, as the error the user is told: **the kind its own process gave**,
    /// from the error document it wrote (`invalid_request` for a configuration it could not
    /// load, `denied` for a place it refuses, `internal` for a defect), with its words and its
    /// exit code; `unavailable`, `component: "daemon"`, only when the process ended without
    /// saying one (it was killed, or it crashed), with whatever it said on its standard error.
    fn failure(self, status: std::process::ExitStatus, data_dir: &std::path::Path) -> Ended {
        let said = self.reader.join().unwrap_or_default();
        let document = self.document.join().unwrap_or_default();
        let log = crate::daemon::log::log_path(data_dir);
        if let Some((words, kind)) = said_by_process(&document) {
            return Ended {
                lost_the_store: lost_the_store(&kind),
                error: AppError::reported(
                    kind,
                    messages::daemon_did_not_start(status.code(), &words, &log),
                ),
            };
        }
        // What the process said as a line of an error of its own, which ends with its own next
        // step when it is an `internal` one; this message has its own, and says it once.
        let said = messages::without_internal_next(
            said.trim()
                .split_once("): ")
                .filter(|(kind, _)| kind.starts_with("error ("))
                .map_or(said.trim(), |(_, reason)| reason),
        )
        .to_owned();
        Ended {
            error: AppError::daemon_unusable(messages::daemon_did_not_start(
                status.code(),
                &said,
                &log,
            )),
            lost_the_store: false,
        }
    }
}

/// As [`start`]; `value` says whether it prints its JSON value (a restart prints its own), and
/// `gone` what is said of a dead daemon's socket (a restart has looked before).
fn start_with(loaded: &Loaded, out: &Output, value: bool, gone: Gone) -> Result<(), AppError> {
    let (run_dir, data_dir) = places(loaded)?;
    // A daemon that is ending is none: it is waited out below, and another is started.
    if let Some(daemon) = find(loaded, gone)?.filter(|daemon| !is_ending(daemon)) {
        if !daemon.usable() {
            return Err(daemon.refusal().error());
        }
        say_started(
            out,
            &daemon.hello.runtime_version,
            daemon.peer.pid,
            &daemon.socket,
            true,
            value,
        );
        return Ok(());
    }
    let mut spawned = Some(spawn_daemon(loaded)?);
    let begun = Instant::now();
    let limit = Duration::from_millis(LIM_O23_DAEMON_START_MS);
    // Why the last process started here lost the store to another, when one did.
    let mut lost: Option<AppError> = None;
    let mut confirm = holder::Confirm::default();
    // What the last look at who holds the store could not tell, when it could not (§19.5).
    let mut untold: Option<holder::Untold> = None;
    loop {
        if let Some(s) = spawned.as_mut()
            && let Ok(Some(status)) = s.child.try_wait()
        {
            let ended = spawned
                .take()
                .expect("just seen")
                .failure(status, &data_dir);
            if !ended.lost_the_store {
                return Err(ended.error);
            }
            lost = Some(ended.error);
        }
        if let Ok(Reach::Daemon(daemon)) = connect::reach(&run_dir, &data_dir, loaded)
            && !is_ending(&daemon)
        {
            if daemon.hello.runtime_version == crate::daemon::wire::runtime_version() {
                // The process started here, or a daemon that got the store before it did.
                let own = spawned
                    .as_ref()
                    .is_some_and(|s| daemon.peer.pid.is_none_or(|pid| pid == s.child.id()));
                say_started(
                    out,
                    &daemon.hello.runtime_version,
                    daemon.peer.pid,
                    &daemon.socket,
                    !own,
                    value,
                );
                // The child is the daemon's own (or ends by itself): it is not waited for.
                if let Some(s) = spawned.take() {
                    std::mem::forget(s.child);
                }
                return Ok(());
            }
            // The store is a daemon's of another version: nothing here will take it.
            if spawned.is_none() {
                return Err(daemon.refusal().error());
            }
        }
        // The process started here lost the store: to a daemon, which is waited for to serve or
        // to end; to nothing any more, and another is started; or to something that is no daemon,
        // which is why the start fails. A holder that cannot be told is none of these: it is
        // waited for as a daemon is, within LIM-O23.
        if spawned.is_none() {
            untold = None;
            match confirm.look(holder::who_holds(&run_dir, &data_dir), Instant::now()) {
                Some(Held::Free) => spawned = Some(spawn_daemon(loaded)?),
                Some(Held::Other(_)) => {
                    return Err(lost.expect("no process runs only once one lost the store"));
                }
                Some(Held::Unknown(why)) => untold = Some(why),
                Some(Held::Daemon(_)) | None => {}
            }
        }
        if begun.elapsed() >= limit {
            if let Some(mut s) = spawned.take() {
                let _ = s.child.kill();
                let _ = s.child.wait();
            } else if let Some(why) = untold {
                return Err(unusable(messages::daemon_start_holder_untold(
                    LIM_O23_DAEMON_START_MS,
                    why,
                )));
            } else if let Some(why) = lost {
                return Err(why);
            }
            return Err(unusable(messages::daemon_start_timed_out(
                LIM_O23_DAEMON_START_MS,
                &crate::daemon::log::log_path(&data_dir),
            )));
        }
        std::thread::sleep(POLL);
    }
}

/// Whether a daemon that greeted is on its way out: it refuses every request but `stop` because
/// it is stopping, so that nothing of a command's can have been applied by it.
pub fn is_ending(daemon: &Daemon) -> bool {
    daemon
        .answer
        .refusal
        .as_ref()
        .is_some_and(|refusal| refusal.kind == wire::RefusalKind::Stopping)
}

/// The test seam of the on-demand start's race: `MIMLYS_ON_DEMAND_SPAWN_AT_MS=<epoch ms>` makes a
/// **client** (in a debug build only) wait for that instant before it starts a daemon, so that two
/// clients that began apart start theirs at the same moment, and the store's lock has to decide.
pub const SPAWN_AT_ENV: &str = "MIMLYS_ON_DEMAND_SPAWN_AT_MS";

/// The test seam of a start that fails: `MIMLYS_DAEMON_START_FAILS=<reason>` makes the daemon
/// process (in a debug build only) end at once with that reason, as a daemon that cannot start does.
pub const START_FAILS_ENV: &str = "MIMLYS_DAEMON_START_FAILS";

/// With [`START_FAILS_ENV`] (a debug build only), the kind the failing process says it has:
/// `invalid_request`, `denied` (an untrusted place) or `unavailable` (the model backend); another
/// word, or none, is `internal`. Lets a test see the kind of a start that failed, on every
/// platform, with no real cause to arrange. `silent` ends the process, with code 3, saying nothing.
pub const START_FAILS_AS_ENV: &str = "MIMLYS_DAEMON_START_FAILS_AS";

/// Whether nobody holds the store: its lock is free, or there is no store yet.
fn store_is_free(data_dir: &std::path::Path) -> bool {
    mimlys_persist::open_read_only(data_dir)
        .map(|store| store.probe_lock() == mimlys_persist::LockState::Free)
        .unwrap_or(true)
}

/// The daemon [`start_on_demand`] came to, and whether this command started it.
pub struct Started {
    /// The daemon, greeted and usable.
    pub daemon: Box<Daemon>,
    /// This command's own process started it.
    pub by_this_command: bool,
}

/// The on-demand start (`[runtime] serve = "on_demand"`; external design §19.5; REQ-CLI-008): the
/// client that finds no daemon starts one, detached, waits for its hello (LIM-O23), says once that
/// it started one with its pid, and returns it for the request to go through.
///
/// - **Two clients at once:** each may start one; **the store's lock decides**. The daemon that
///   does not get it ends at once, naming the holder, and its client waits for the other's hello
///   and goes through that daemon (it says nothing of having started one: it did not). Should that
///   one end first, the client starts another.
/// - **A store that someone else holds** (a daemon another client is starting, or an embedded
///   runtime) is waited for, up to LIM-O23, for it to be a daemon that answers; a client that
///   waits longer than LIM-O14 says whose the store is.
/// - **A start that fails says why** (what the process said, or its exit code), when the store is
///   free: there is no other holder to wait for. The command then **does not run embedded**: a user
///   who asked for a daemon is not given another mode without being told.
pub fn start_on_demand(loaded: &Loaded, mut met_ending: bool) -> Result<Started, AppError> {
    let (run_dir, data_dir) = places(loaded)?;
    let begun = Instant::now();
    let limit = Duration::from_millis(LIM_O23_DAEMON_START_MS);
    let mut spawned: Option<Spawned> = None;
    let mut failure: Option<AppError> = None;
    let mut said_waiting = false;
    let mut failing = Failing::default();
    loop {
        // A daemon that answers: the one this client started, or the one another client did.
        match connect::reach(&run_dir, &data_dir, loaded) {
            Ok(Reach::Daemon(daemon)) if !is_ending(&daemon) => {
                if !daemon.usable() {
                    if let Some(mut s) = spawned.take() {
                        let _ = s.child.kill();
                    }
                    return Err(daemon.refusal().error());
                }
                let mut by_this_command = false;
                if let Some(s) = spawned.take() {
                    if daemon.peer.pid == Some(s.child.id()) {
                        by_this_command = true;
                        let idle = loaded.config.runtime.daemon_idle.text();
                        crate::output::diag(messages::daemon_started_on_demand(
                            s.child.id(),
                            &idle,
                        ));
                    }
                    // The child is the daemon's own (or has ended): it is not waited for.
                    std::mem::forget(s.child);
                }
                return Ok(Started {
                    daemon,
                    by_this_command,
                });
            }
            // None yet, or one that is ending.
            Ok(reached) => {
                met_ending |= matches!(reached, Reach::Daemon(_));
                failing.answered();
            }
            // Once an ending daemon has been met, a look that fails can have met it as it
            // closed ([`Failing`]).
            Err(e)
                if met_ending
                    && !e.is_refusal()
                    && failing.look_again(holder::who_holds(&run_dir, &data_dir)) => {}
            Err(e) => {
                if let Some(mut s) = spawned.take() {
                    let _ = s.child.kill();
                }
                return Err(AppError::from(e));
            }
        }
        // The process this client started has ended. If it did not lose the store to another and
        // nobody holds it, it could not start, and says why. Otherwise whoever holds it, or held
        // it a moment ago, is what this client waits for: when that holder is gone the store is
        // free, and this client starts another daemon below, for nobody else will.
        if let Some(s) = spawned.as_mut()
            && let Ok(Some(status)) = s.child.try_wait()
        {
            let s = spawned.take().expect("just seen");
            let ended = s.failure(status, &data_dir);
            if !ended.lost_the_store && store_is_free(&data_dir) {
                // It ran and was ended before this command could use it: nothing was sent
                // (§19.5). One that could not start says why.
                return Err(if status.success() {
                    AppError::Runtime(daemon_lost(false, messages::DAEMON_STARTED_AND_GONE, ""))
                } else {
                    ended.error
                });
            }
            failure = Some(ended.error);
        }
        // Nobody holds the store and this client has no process running: start one.
        if spawned.is_none() && store_is_free(&data_dir) {
            if cfg!(debug_assertions)
                && let Some(at) = std::env::var(SPAWN_AT_ENV)
                    .ok()
                    .and_then(|v| v.parse::<u64>().ok())
            {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(0));
                if at > now {
                    std::thread::sleep(Duration::from_millis(at - now));
                }
            }
            spawned = Some(spawn_daemon(loaded)?);
            // The seam of a daemon that is gone before it is greeted: see the transport's.
            crate::daemon::server::hold_at(
                crate::daemon::transport::HOLD_AT_THE_REQUEST_ENV,
                "spawned",
            );
        }
        if begun.elapsed() >= limit {
            if let Some(mut s) = spawned.take() {
                let _ = s.child.kill();
                let _ = s.child.wait();
            }
            return Err(failure.unwrap_or_else(|| {
                unusable(if store_is_free(&data_dir) {
                    messages::daemon_start_timed_out(
                        LIM_O23_DAEMON_START_MS,
                        &crate::daemon::log::log_path(&data_dir),
                    )
                } else {
                    messages::daemon_on_demand_store_held(
                        &crate::app::store_in_use(&data_dir).to_string(),
                    )
                })
            }));
        }
        if !said_waiting
            && spawned.is_none()
            && begun.elapsed()
                >= Duration::from_millis(mimlys_core::limits::LIM_O14_DAEMON_CONNECT_MS)
        {
            said_waiting = true;
            crate::output::diag(messages::daemon_waiting_for_the_store(
                &crate::app::store_in_use(&data_dir).to_string(),
            ));
        }
        std::thread::sleep(POLL);
    }
}

/// What makes the process `start` spawns a daemon and no child of the terminal. On Unix it leads a
/// session of its own once it runs (`serve_here`). On Windows it is made with no console window and
/// in a process group of its own, so that the terminal's Ctrl-C and its closing do not reach it.
/// (`DETACHED_PROCESS` would leave it no console at all, and each console program it starts, a tool
/// server for one, would open a window of its own: `CREATE_NO_WINDOW` gives it a console that
/// has none, which its children share.)
#[cfg(windows)]
fn detach(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
}

#[cfg(unix)]
fn detach(_command: &mut std::process::Command) {}

fn say_started(
    out: &Output,
    version: &str,
    pid: Option<u32>,
    socket: &std::path::Path,
    was: bool,
    value: bool,
) {
    out.line(messages::daemon_started(
        version,
        pid,
        &socket.to_string_lossy(),
        was,
    ));
    if !value {
        return;
    }
    out.value(&json!({
        "daemon": {
            "running": true,
            "already_running": was,
            "pid": pid,
            "version": version,
            "socket": socket.to_string_lossy(),
        }
    }));
}

/// What a stop did.
pub struct Stopped {
    /// The process of the daemon that was asked.
    pub pid: u32,
    /// The daemons that took the store while that one ended, each stopped too.
    pub also: Vec<u32>,
    /// The tasks the stops paused.
    pub paused: Vec<String>,
    /// The tasks that waited in line and did not start.
    pub queued: Vec<String>,
    /// The tasks it could not pause, because no step ran them: each with its failure (handoff
    /// 018b-8). They stay `running`, and the next start recovers them.
    pub stalled: Vec<wire::StalledTask>,
    /// Set when the store's lock was still held at the end of the wait: nothing is said to have
    /// stopped, and the command fails.
    held: Option<stop_wait::StillHeld>,
}

/// What one daemon answered to `stop`.
struct Answered {
    pid: u32,
    paused: Vec<String>,
    queued: Vec<String>,
    stalled: Vec<wire::StalledTask>,
}

impl Stopped {
    /// The stop of the first daemon that answered.
    fn first(answered: Answered) -> Self {
        Self {
            pid: answered.pid,
            also: Vec::new(),
            paused: answered.paused,
            queued: answered.queued,
            stalled: answered.stalled,
            held: None,
        }
    }

    /// Adds a daemon that took the store and was stopped too. A task is listed once, and one
    /// that any of them paused is listed as paused.
    fn add(&mut self, next: Answered) {
        self.also.push(next.pid);
        for id in next.paused {
            self.queued.retain(|queued| *queued != id);
            if !self.paused.contains(&id) {
                self.paused.push(id);
            }
        }
        for id in next.queued {
            if !self.paused.contains(&id) && !self.queued.contains(&id) {
                self.queued.push(id);
            }
        }
        // A task another daemon paused is not stalled; each stalled task is listed once.
        for task in next.stalled {
            if !self.paused.contains(&task.task_id)
                && !self.stalled.iter().any(|s| s.task_id == task.task_id)
            {
                self.stalled.push(task);
            }
        }
        let paused = &self.paused;
        self.stalled.retain(|s| !paused.contains(&s.task_id));
    }

    /// The `daemon` object of a report: the processes and the tasks, never `running`. `stalled`
    /// is there only when a task could not be paused (handoff 018b-8).
    fn report(&self) -> serde_json::Value {
        let mut daemon = json!({
            "pid": self.pid,
            "paused": self.paused,
            "queued": self.queued,
        });
        if !self.stalled.is_empty() {
            daemon["stalled"] = json!(self.stalled);
        }
        if !self.also.is_empty() {
            daemon["also_stopped"] = json!(self.also);
        }
        daemon
    }
}

/// An action that cannot be undone, in a task the stop pauses, which the stop waits for.
struct Waited {
    task_id: mimlys_core::ids::TaskId,
    action_id: mimlys_core::ids::ActionId,
    tool: String,
}

/// While a stop waits for the daemon's answer: says, once for each, which action of which task the
/// daemon waits for and until when at the latest (external design §19.5), so that a wait of up to
/// LIM-O24 for something that cannot be undone is never silent. The client reads the store as any
/// reader does (REQ-PERS-013): the daemon's answer is a single frame and is fixed for every
/// version, so it carries nothing of this. The deadline is the action's own, counted from when the
/// client first saw it in flight (it may have begun earlier, so this is a bound, never early), and
/// never past the stop's own limit (`within`, what the client waits for this daemon's answer).
fn watch_the_wait(
    data_dir: PathBuf,
    begun: Instant,
    within: Duration,
    done: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> std::thread::JoinHandle<Vec<Waited>> {
    std::thread::spawn(move || {
        use mimlys_core::clock::{Clock, SystemClock};
        use mimlys_core::spi::PersistenceRead;
        let mut waited: Vec<Waited> = Vec::new();
        let Ok(store) = mimlys_persist::open_read_only(&data_dir) else {
            return waited;
        };
        let poll = Duration::from_millis(crate::commands::events::EVENTS_POLL_MS);
        let mut last = Instant::now()
            .checked_sub(poll)
            .unwrap_or_else(Instant::now);
        while !done.load(std::sync::atomic::Ordering::SeqCst) {
            if last.elapsed() >= poll {
                last = Instant::now();
                for task_id in store.tasks_in_state("running").unwrap_or_default() {
                    let Ok(Some(action)) = store.load_running_action(task_id) else {
                        continue;
                    };
                    let effect = action.content().effect();
                    if mimlys_core::action::can_be_undone(effect)
                        || waited.iter().any(|w| w.action_id == action.action_id)
                    {
                        continue;
                    }
                    let left = within.saturating_sub(begun.elapsed()).as_millis();
                    let wait_ms = i64::try_from(left)
                        .unwrap_or(i64::MAX)
                        .min(action.content().deadline_ms().max(0));
                    let until = SystemClock
                        .now()
                        .plus_millis(wait_ms)
                        .map(|t| t.to_rfc3339())
                        .unwrap_or_default();
                    crate::output::diag(messages::daemon_stop_waits(
                        &task_id.to_string(),
                        action.content().tool(),
                        effect.kind,
                        &until,
                    ));
                    waited.push(Waited {
                        task_id,
                        action_id: action.action_id,
                        tool: action.content().tool().to_owned(),
                    });
                }
            }
            std::thread::sleep(POLL);
        }
        waited
    })
}

/// Says again, for each action the stop waited for, how the wait ended: the action finished, or the
/// daemon ended at its limit before it did and what it did is unknown (REQ-CLI-005).
fn say_the_wait_ended(data_dir: &std::path::Path, waited: &[Waited]) {
    use mimlys_core::action::ActionStatus;
    use mimlys_core::spi::PersistenceRead;
    let store = mimlys_persist::open_read_only(data_dir).ok();
    for w in waited {
        let status = store
            .as_ref()
            .and_then(|s| s.load_actions(w.task_id).ok())
            .and_then(|actions| actions.into_iter().find(|a| a.action_id == w.action_id))
            .map(|a| a.status);
        let finished = status
            .as_ref()
            .is_some_and(|s| s.is_terminal() && *s != ActionStatus::Unknown);
        let (task, tool) = (w.task_id.to_string(), w.tool.as_str());
        crate::output::diag(if finished {
            messages::daemon_stop_wait_finished(&task, tool)
        } else {
            messages::daemon_stop_wait_gave_up(&task, tool)
        });
    }
}

/// Sends `stop` to the daemon and waits for its answer, for at most `within` (LIM-O24 for the
/// first daemon; what is left of the stop's own wait for one that took the store meanwhile).
/// While it waits it says what it waits for ([`watch_the_wait`]), and says again when that ends.
fn send_stop(
    mut daemon: Box<Daemon>,
    data_dir: &std::path::Path,
    within: Duration,
) -> Result<Answered, AppError> {
    let begun = Instant::now();
    // The timeout is set before `stop` is sent, while the daemon is certain to be there; and a
    // daemon that has answered and gone by the time it is set is its end, not an error
    // (`socket::set_timeouts`): what it answered is read.
    plat::set_timeouts(&daemon.stream, Some(within), None).map_err(|e| unusable(e.to_string()))?;
    wire::write(&mut daemon.stream, &Request::Stop).map_err(|e| unusable(e.to_string()))?;
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let watch = watch_the_wait(
        data_dir.to_path_buf(),
        begun,
        within,
        std::sync::Arc::clone(&done),
    );
    let reply = wire::read::<Reply>(&mut daemon.stream);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let waited = watch.join().unwrap_or_default();
    // The wait is over when the daemon has answered; a daemon that did not answer is the
    // command's error, and says nothing of what the action came to.
    if reply.is_ok() {
        say_the_wait_ended(data_dir, &waited);
    }
    let reply = reply.map_err(|e| unusable(e.to_string()))?;
    let Reply::Stopped {
        pid,
        paused,
        queued,
        stalled,
    } = reply
    else {
        return Err(unusable(format!("the daemon answered {reply:?} to stop")));
    };
    Ok(Answered {
        pid,
        paused,
        queued,
        stalled,
    })
}

/// The test seam of the wait after a stop (handoff 018g-2): `MIMLYS_HOLD_STOP_BEFORE_WAIT=<file>`
/// makes `daemon stop`, **in a build with `debug_assertions` on only**, write the file once the
/// daemon has answered (or, with none answering, once a daemon is seen to hold the store), and
/// go on to wait for the store only when the file is removed (at most 60 s), so that a test says
/// who holds the store when it looks.
pub const HOLD_STOP_ENV: &str = "MIMLYS_HOLD_STOP_BEFORE_WAIT";

/// The test seam of the wait's length (handoff 018g-2): `MIMLYS_DAEMON_STOP_WAIT_MS=<ms>`, **in a
/// build with `debug_assertions` on only**, in place of LIM-O23.
pub const STOP_WAIT_ENV: &str = "MIMLYS_DAEMON_STOP_WAIT_MS";

/// The seam: see [`HOLD_STOP_ENV`].
fn hold_stop_seam() {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(marker) = std::env::var_os(HOLD_STOP_ENV).filter(|v| !v.is_empty()) else {
        return;
    };
    let marker = PathBuf::from(marker);
    if std::fs::write(&marker, b"held").is_err() {
        return;
    }
    let begun = Instant::now();
    while marker.exists() && begun.elapsed() < SEAM_WAIT {
        std::thread::sleep(POLL);
    }
}

/// How long a stop waits for a store that is still held.
fn stop_wait_limit() -> Duration {
    let seam = if cfg!(debug_assertions) {
        std::env::var(STOP_WAIT_ENV)
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
    } else {
        None
    };
    Duration::from_millis(seam.unwrap_or(LIM_O23_DAEMON_START_MS))
}

/// The wait of a stop on this machine: the store's lock, and the daemon that serves it.
struct AfterStop<'a> {
    run_dir: &'a std::path::Path,
    data_dir: &'a std::path::Path,
    loaded: &'a Loaded,
    /// What was stopped so far; none yet when no daemon had answered when the command looked.
    stopped: Option<Stopped>,
}

impl stop_wait::Looks for AfterStop<'_> {
    fn now(&mut self) -> Instant {
        Instant::now()
    }

    fn lock_state(&mut self) -> mimlys_persist::LockState {
        mimlys_persist::lock_state(self.data_dir)
    }

    fn who(&mut self) -> Held {
        holder::who_holds(self.run_dir, self.data_dir)
    }

    fn stop_another(&mut self, left: Duration) {
        // What cannot be reached now (a daemon that ends, one that does not serve yet) is looked
        // for again; a store that stays held is what the command says in the end.
        let Ok(Reach::Daemon(daemon)) = connect::reach(self.run_dir, self.data_dir, self.loaded)
        else {
            return;
        };
        let new = daemon.peer.pid.is_some_and(|pid| {
            self.stopped
                .as_ref()
                .is_none_or(|stopped| pid != stopped.pid && !stopped.also.contains(&pid))
        });
        if !new {
            return;
        }
        // Its answer is waited for no longer than what is left of the one wait.
        let within = left.min(Duration::from_millis(LIM_O24_DAEMON_STOP_MS));
        if let Ok(answered) = send_stop(daemon, self.data_dir, within) {
            match &mut self.stopped {
                Some(stopped) => stopped.add(answered),
                none => *none = Some(Stopped::first(answered)),
            }
        }
    }

    fn pause(&mut self) {
        std::thread::sleep(POLL);
    }
}

/// Waits after the first daemon's answer to `stop` for the store's lock to be free, stopping each
/// daemon that takes it meanwhile (external design §19.5). **The wait has one bound,** LIM-O23
/// from that answer.
fn after_answer(loaded: &Loaded, first: Answered) -> Result<Stopped, AppError> {
    let (run_dir, data_dir) = places(loaded)?;
    let until = Instant::now() + stop_wait_limit();
    hold_stop_seam();
    let mut looks = AfterStop {
        run_dir: &run_dir,
        data_dir: &data_dir,
        loaded,
        stopped: Some(Stopped::first(first)),
    };
    let held = stop_wait::until_free(&mut looks, until).err();
    let mut stopped = looks.stopped.expect("it began with one");
    stopped.held = held;
    Ok(stopped)
}

/// Stops the daemon, then waits ([`after_answer`]).
fn stop_daemon(daemon: Box<Daemon>, loaded: &Loaded) -> Result<Stopped, AppError> {
    let (_, data_dir) = places(loaded)?;
    let first = send_stop(
        daemon,
        &data_dir,
        Duration::from_millis(LIM_O24_DAEMON_STOP_MS),
    )?;
    after_answer(loaded, first)
}

/// What a stop that found no daemon answering came to.
enum Unanswered {
    /// No daemon runs. `holder`: the store is held all the same, by a process that is no daemon
    /// (a command that runs embedded), which was read and is named.
    None { holder: Option<u32> },
    /// A daemon that held the store answered after all, and was stopped.
    Stopped(Stopped),
    /// A daemon held the store, none answered, and the store is held still.
    Held(stop_wait::StillHeld),
}

/// A `stop` (or `restart`) that found no daemon answering (external design §19.5): while a daemon
/// holds the store (it is starting, has not placed its socket, or is ending) it is waited for as
/// after a stop, and stopped if it comes to answer.
fn stop_unanswered(loaded: &Loaded) -> Result<Unanswered, AppError> {
    let (run_dir, data_dir) = places(loaded)?;
    let mut looks = AfterStop {
        run_dir: &run_dir,
        data_dir: &data_dir,
        loaded,
        stopped: None,
    };
    // One bound for all of it: a holder that cannot be told is waited on within it, and so is a
    // daemon's hold of the store after that.
    let until = Instant::now() + stop_wait_limit();
    match stop_wait::first_holder(&mut looks, until) {
        Held::Free => return Ok(Unanswered::None { holder: None }),
        Held::Other(holder) => {
            return Ok(Unanswered::None {
                holder: Some(holder),
            });
        }
        // Whether a daemon holds the store could not be told within the bound: "no daemon runs"
        // is not said (§19.5, "A holder that cannot be told is not taken for something else").
        Held::Unknown(why) => return Err(unusable(messages::daemon_stop_holder_untold(why))),
        Held::Daemon(_) => {}
    }
    hold_stop_seam();
    let held = stop_wait::until_free(&mut looks, until).err();
    Ok(after_unanswered(looks.stopped, held))
}

/// What the wait of a stop that no daemon had answered came to: a daemon that answered during it
/// and was stopped, **with what holds the store still**; else the holder that never answered; else
/// no daemon at all.
fn after_unanswered(stopped: Option<Stopped>, held: Option<stop_wait::StillHeld>) -> Unanswered {
    match (stopped, held) {
        (Some(mut stopped), held) => {
            stopped.held = held;
            Unanswered::Stopped(stopped)
        }
        (None, Some(held)) => Unanswered::Held(held),
        (None, None) => Unanswered::None { holder: None },
    }
}

/// Stops what a `stop` (or `restart`) found: the daemon that answered; with none, what
/// [`stop_unanswered`] comes to. So too with a daemon that was ending and ended before it answered
/// `stop`, which may be asked again: the command does not fail for it (§19.5).
fn stop_found(loaded: &Loaded, found: Option<Box<Daemon>>) -> Result<Unanswered, AppError> {
    let Some(daemon) = found else {
        return stop_unanswered(loaded);
    };
    let ending = is_ending(&daemon);
    match stop_daemon(daemon, loaded) {
        Ok(stopped) => Ok(Unanswered::Stopped(stopped)),
        Err(_) if ending => stop_unanswered(loaded),
        Err(e) => Err(e),
    }
}

fn say_tasks(out: &Output, stopped: &Stopped) {
    for id in &stopped.paused {
        out.line(messages::daemon_paused(id));
    }
    for id in &stopped.queued {
        out.line(messages::daemon_queued_not_started(id));
    }
    for task in &stopped.stalled {
        out.line(messages::daemon_stalled(&task.task_id, &task.error));
    }
}

/// The lines of a stop, without its JSON: `restart` prints one JSON value at its end.
fn say_stopped_lines(out: &Output, stopped: &Stopped) {
    out.line(messages::daemon_stopped(stopped.pid));
    for pid in &stopped.also {
        out.line(messages::daemon_also_stopped(*pid));
    }
    say_tasks(out, stopped);
}

fn say_stopped(out: &Output, stopped: &Stopped) {
    say_stopped_lines(out, stopped);
    let mut daemon = stopped.report();
    daemon["running"] = json!(false);
    out.value(&json!({ "daemon": daemon }));
}

/// The words of a stop whose wait ran out with the store held: the daemons that answered `stop`,
/// when any did, and who holds the store.
fn still_held_words(stopped: Option<&Stopped>, held: stop_wait::StillHeld) -> String {
    let answered: Vec<u32> = stopped
        .map(|s| {
            std::iter::once(s.pid)
                .chain(s.also.iter().copied())
                .collect()
        })
        .unwrap_or_default();
    messages::daemon_unusable(&messages::daemon_store_still_held(&answered, held.holder))
}

/// The `daemon` object of that failure's report: what the daemons that answered paused and left
/// in line, if any did, and the process that holds the store. Never `running`.
fn still_held_object(stopped: Option<&Stopped>, held: stop_wait::StillHeld) -> serde_json::Value {
    let mut daemon = stopped.map_or_else(|| json!({ "paused": [], "queued": [] }), Stopped::report);
    daemon["holder_pid"] = json!(held.holder);
    daemon
}

/// The failure of a stop whose wait ran out with the store held. No daemon is said to have
/// stopped. What was paused is said all the same, because the person resumes it; with `--json` it
/// is the report beside the error. `restart` adds that it did not restart.
fn still_held(
    out: &Output,
    stopped: Option<&Stopped>,
    held: stop_wait::StillHeld,
    restart: bool,
) -> AppError {
    if let Some(stopped) = stopped {
        say_tasks(out, stopped);
    }
    let mut daemon = still_held_object(stopped, held);
    if restart {
        daemon["restarted"] = json!(false);
    }
    AppError::Partial {
        message: still_held_words(stopped, held),
        report: json!({ "daemon": daemon }),
        fault: Fault::Unavailable(Component::Daemon),
    }
}

/// What a daemon that was stopped for another request (`toolchain revoke --all`) came to, once
/// waited for as `daemon stop` waits.
pub struct StoppedForRequest {
    /// The `daemon` object of the request's report: `stopped: true` with the process and the
    /// tasks, or, with the store held still, the same without `stopped` and with `holder_pid`.
    pub daemon: serde_json::Value,
    /// The words of the failure, when the store is held still: `unavailable`, the daemon's.
    pub still_held: Option<String>,
}

/// The report and the words of a stop made for another request.
fn stopped_for_request(stopped: &Stopped) -> StoppedForRequest {
    match stopped.held {
        Some(held) => StoppedForRequest {
            daemon: still_held_object(Some(stopped), held),
            still_held: Some(still_held_words(Some(stopped), held)),
        },
        None => {
            let mut daemon = stopped.report();
            daemon["stopped"] = json!(true);
            StoppedForRequest {
                daemon,
                still_held: None,
            }
        }
    }
}

/// Waits for a daemon that another request stopped as [`stop`] waits for one it stopped itself
/// (external design §19.5: `toolchain revoke --all`), and says what `stop` says.
pub fn wait_for_stopped(
    loaded: &Loaded,
    answered: &wire::DaemonStopped,
    out: &Output,
) -> Result<StoppedForRequest, AppError> {
    let stopped = after_answer(
        loaded,
        Answered {
            pid: answered.pid,
            paused: answered.paused.clone(),
            queued: answered.queued.clone(),
            stalled: answered.stalled.clone(),
        },
    )?;
    if stopped.held.is_some() {
        say_tasks(out, &stopped);
    } else {
        say_stopped_lines(out, &stopped);
    }
    Ok(stopped_for_request(&stopped))
}

/// Says that no daemon runs, naming the process that holds the store when one does.
fn say_none_to_stop(out: &Output, holder: Option<u32>) {
    let mut daemon = json!({ "running": false });
    match holder {
        Some(holder) => {
            out.line(messages::daemon_none_to_stop_store_held(holder));
            daemon["holder_pid"] = json!(holder);
        }
        None => out.line(messages::DAEMON_NONE_TO_STOP),
    }
    out.value(&json!({ "daemon": daemon }));
}

/// `daemon stop`.
pub fn stop(loaded: &Loaded, out: &Output) -> Result<(), AppError> {
    let stopped = match stop_found(loaded, find(loaded, Gone::Say)?)? {
        Unanswered::None { holder } => {
            say_none_to_stop(out, holder);
            return Ok(());
        }
        Unanswered::Stopped(stopped) => stopped,
        Unanswered::Held(held) => return Err(still_held(out, None, held, false)),
    };
    if let Some(held) = stopped.held {
        return Err(still_held(out, Some(&stopped), held, false));
    }
    say_stopped(out, &stopped);
    Ok(())
}

/// `daemon restart`: a stop, a start, and the resumption of exactly the tasks the stop paused.
pub fn restart(loaded: &Loaded, out: &Output) -> Result<(), AppError> {
    // A daemon that holds the store without answering is waited for and stopped, as `stop` does
    // it; a store that something else holds is what the start below says.
    let stopped = match stop_found(loaded, find(loaded, Gone::Say)?)? {
        Unanswered::None { .. } => None,
        Unanswered::Stopped(stopped) => Some(stopped),
        Unanswered::Held(held) => return Err(still_held(out, None, held, true)),
    };
    if let Some(stopped) = &stopped {
        if let Some(held) = stopped.held {
            // Nothing is started beside a store that is held.
            return Err(still_held(out, Some(stopped), held, true));
        }
        say_stopped_lines(out, stopped);
    }
    start_with(loaded, out, stopped.is_none(), Gone::Quiet)?;
    let Some(stopped) = stopped else {
        return Ok(());
    };
    // What the start made of each task the stop found stalled, read now (handoff 018b-10): the
    // lines come before the resumptions, which are for the stop's other tasks.
    let after_start = say_stalled_after_start(loaded, out, &stopped.stalled);
    let Some(mut daemon) = find(loaded, Gone::Quiet)? else {
        return Err(unusable("the daemon that was started does not answer"));
    };
    let session = Session {
        id: format!("pid:{}", std::process::id()),
        os_user: crate::app::os_user(),
    };
    let mut resumed = Vec::new();
    let mut back_in_line = Vec::new();
    // First what the stop paused, which ran ahead of the line; then the tasks that waited in it,
    // in their order, so that the new daemon's line is the old one (external design §19.5).
    for (id, queued) in stopped
        .paused
        .iter()
        .map(|id| (id, false))
        .chain(stopped.queued.iter().map(|id| (id, true)))
    {
        let Ok(task_id) = uuid::Uuid::parse_str(id).map(TaskId::from_uuid) else {
            continue;
        };
        let answer = control_once(
            &mut daemon,
            Envelope {
                request_id: RequestId::new(&SystemIds),
                session: session.clone(),
                request: Control::ResumeTask {
                    task_id,
                    extend: None,
                },
            },
            &|_| {},
            &format!("mimlys task show {id}"),
        )?;
        // What the daemon did with it: started it, put it in line behind a task, or refused.
        let (started, behind) = match answer.outcome {
            Outcome::Done(ControlReply::Queued { line, .. }) => (false, Some(line.behind)),
            Outcome::Done(ControlReply::Task(_)) | Outcome::AlreadyApplied(_) => (true, None),
            Outcome::Failed(error) => {
                crate::output::diag(if queued {
                    messages::daemon_not_back_in_line(id, &error.to_string())
                } else {
                    messages::daemon_not_resumed(id, &error.to_string())
                });
                continue;
            }
            Outcome::Done(_) => continue,
        };
        let behind = behind.map(|b| b.to_string());
        if queued {
            out.line(messages::daemon_back_in_line(id, behind.as_deref()));
            back_in_line.push(id.clone());
        } else {
            out.line(if started {
                messages::daemon_resumed(id)
            } else {
                messages::daemon_back_in_line(id, behind.as_deref())
            });
            resumed.push(id.clone());
        }
    }
    let mut daemon = json!({ "restarted": true, "resumed": resumed, "back_in_line": back_in_line });
    // Present only when the stop found a task stalled, as in a stop's report.
    if !after_start.is_empty() {
        daemon["stalled"] = json!(after_start);
    }
    out.value(&json!({ "daemon": daemon }));
    Ok(())
}

/// The state of a task the stop found stalled, as `task show` reads it after the start: the words
/// it uses for the line, and the task's record, whose `state` and `halt_reason` the report copies.
fn state_after_start(
    app: &Result<crate::app::ReadApp, String>,
    task_id: &str,
) -> Result<(String, serde_json::Value), String> {
    use mimlys_core::runtime::TaskShown;
    let app = app.as_ref().map_err(Clone::clone)?;
    let id = uuid::Uuid::parse_str(task_id)
        .map(TaskId::from_uuid)
        .map_err(|e| e.to_string())?;
    match app.reader.show_task(id).map_err(|e| e.to_string())? {
        TaskShown::Whole { view, .. } => {
            let record = serde_json::to_value(&view.task).map_err(|e| e.to_string())?;
            Ok((
                messages::state_text_after(&view.task.state, view.rollback_failed),
                record,
            ))
        }
        TaskShown::Newer { .. } => Err("its record was written by a newer release".to_owned()),
    }
}

/// `daemon restart`: one line for each task the stop found stalled, after the start's line, with
/// the state the task is in now, read as `task show` reads it: the record, and the new daemon's own
/// list of the tasks no step runs over it (handoff 018b-11: the start can drive a recovered task,
/// which can stall again at once, and the store alone says `running` of it). A read that fails is
/// said on standard error naming `mimlys task show <id>`, and the restart goes on. Returns the
/// entries of `daemon.stalled`: the failure the stop reported, the state and halt reason read
/// (neither, for a task that could not be read), and `stalled_again` for a task that stalled again.
fn say_stalled_after_start(
    loaded: &Loaded,
    out: &Output,
    stalled: &[wire::StalledTask],
) -> Vec<serde_json::Value> {
    if stalled.is_empty() {
        return Vec::new();
    }
    let app = crate::app::ReadApp::open(loaded.clone()).map_err(|e| e.to_string());
    // What the daemon says no step runs, asked once, after the record is read of each task: the
    // order `task show` has.
    let again = |task_id: &str, read: &Result<(String, serde_json::Value), String>| {
        read.is_ok()
            .then(|| stalled_in(loaded))
            .and_then(|now| now.into_iter().find(|s| s.task_id == task_id))
    };
    stalled
        .iter()
        .map(|task| {
            let read = state_after_start(&app, &task.task_id);
            let again = again(&task.task_id, &read);
            let (entry, said) = after_start_of(read, again.as_ref(), task);
            match said {
                Ok(line) => out.line(line),
                Err(diagnostic) => crate::output::diag(diagnostic),
            }
            entry
        })
        .collect()
}

/// What `restart` says of one stalled task, from what was read of it after the start: the entry of
/// `daemon.stalled`, and the line for standard output (`Ok`) or for standard error (`Err`, the read
/// failed). The entry carries `state` and `halt_reason` only when the task was read.
fn after_start_of(
    read: Result<(String, serde_json::Value), String>,
    again: Option<&wire::StalledTask>,
    task: &wire::StalledTask,
) -> (serde_json::Value, Result<String, String>) {
    let mut entry = json!({ "task_id": task.task_id, "error": task.error });
    match read {
        Ok((words, record)) => {
            entry["state"] = record["state"].clone();
            if let Some(reason) = record.get("halt_reason") {
                entry["halt_reason"] = reason.clone();
            }
            // A task the start drove and that stalled again: `{error}`, the shape of `task show
            // --json`'s `stalled`. Only a task the record says is `running` can be one.
            let again = again.filter(|_| record["state"] == "running");
            let line = match again {
                Some(again) => {
                    entry["stalled_again"] = json!({ "error": again.error });
                    messages::daemon_stalled_again_now(&task.task_id, &words, &again.error)
                }
                None => messages::daemon_stalled_now(&task.task_id, &words),
            };
            (entry, Ok(line))
        }
        Err(why) => (
            entry,
            Err(messages::daemon_stalled_unread(&task.task_id, &why)),
        ),
    }
}

/// What a report finds of the daemon, in one look (external design §19.5, "What reports, never
/// waits"). `D` is a greeted daemon and `S` its status (the tests give their own).
#[derive(Debug)]
pub enum Looked<D, S> {
    /// No daemon.
    None,
    /// A daemon, by its process, that holds the store, or was greeted, and gives no status: it is
    /// starting or ending, or it hangs.
    Silent(u32),
    /// A greeted daemon that refuses this client for good, and not because it is ending.
    Refuses(D),
    /// A greeted daemon and what it says of itself.
    Serves(D, S),
}

/// What one look came to, from what it met: `ending` and `usable` of a greeted daemon, `ask` for
/// its status, and `silent`, the process of a daemon that holds the store (or, of one that was
/// greeted, its own). **Silent is what does not answer:** nothing at the address, or no greeting
/// within LIM-O14, while a daemon holds the store. What answered and not as a daemon greets (a
/// connection closed without a word among it) stays the error, as does what mimlys refuses on
/// purpose. An ending daemon that closes a look has removed its socket, and so is met as nothing
/// at the address (§19.5; on Windows, the known limit).
fn looked<D, S>(
    met: Result<Option<D>, connect::ReachError>,
    ending: impl Fn(&D) -> bool,
    usable: impl Fn(&D) -> bool,
    ask: impl FnOnce(&mut D) -> Option<S>,
    silent: impl FnOnce(Option<&D>) -> Option<u32>,
) -> Result<Looked<D, S>, connect::ReachError> {
    let none_or_silent = |pid: Option<u32>| pid.map_or(Looked::None, Looked::Silent);
    Ok(match met {
        Ok(Some(daemon)) if ending(&daemon) => none_or_silent(silent(Some(&daemon))),
        Ok(Some(daemon)) if !usable(&daemon) => Looked::Refuses(daemon),
        Ok(Some(mut daemon)) => match ask(&mut daemon) {
            Some(status) => Looked::Serves(daemon, status),
            None => none_or_silent(silent(Some(&daemon))),
        },
        Ok(None) => none_or_silent(silent(None)),
        Err(e @ connect::ReachError::NoAnswer(_)) => match silent(None) {
            Some(pid) => Looked::Silent(pid),
            None => return Err(e),
        },
        Err(e) => return Err(e),
    })
}

/// A greeted daemon's status, waited for no longer than a hello is (LIM-O14).
fn ask_status(daemon: &mut Box<Daemon>) -> Option<Box<DaemonStatus>> {
    let within = Some(Duration::from_millis(LIM_O14_DAEMON_CONNECT_MS));
    plat::set_timeouts(&daemon.stream, within, within).ok()?;
    wire::write(&mut daemon.stream, &Request::Status).ok()?;
    match wire::read::<Reply>(&mut daemon.stream) {
        Ok(Reply::Status { status }) => Some(status),
        _ => None,
    }
}

/// The tasks a daemon of this data directory says no step runs (handoff 018b-8): how `task show`
/// and `task list` learn that a `running` task is stalled, which the store does not say. One look
/// (the status, bounded as `status`'s is), asked of a daemon this client can use. **Never a
/// failure and never a word on the standard error:** with no daemon, one that cannot be reached,
/// one that refuses this client (another version), or one of an earlier build that says nothing of
/// it, there is nothing to add to what the store says.
#[must_use]
pub fn stalled_in(loaded: &Loaded) -> Vec<wire::StalledTask> {
    match look_once(loaded, Gone::Quiet) {
        Ok(Looked::Serves(_, status)) => status.stalled,
        _ => Vec::new(),
    }
}

/// The process a report of a daemon that gives no status names: the holder of the store, when it
/// is a daemon, and otherwise the one that greeted, when one did.
fn named(held: Held, greeted: Option<u32>) -> Option<u32> {
    match held {
        Held::Daemon(pid) => Some(pid),
        _ => greeted,
    }
}

/// The look of `status` and `daemon status`: **once**, each step of it bounded by LIM-O14, and
/// never a wait for a daemon to start or to end.
pub fn look_once(
    loaded: &Loaded,
    gone: Gone,
) -> Result<Looked<Box<Daemon>, Box<DaemonStatus>>, AppError> {
    let (run_dir, data_dir) = places(loaded)?;
    let met = connect::reach(&run_dir, &data_dir, loaded).map(|reached| daemon_in(reached, gone));
    looked(
        met,
        |daemon| is_ending(daemon),
        |daemon| daemon.usable(),
        ask_status,
        |greeted| {
            named(
                holder::who_holds(&run_dir, &data_dir),
                greeted.and_then(|daemon| daemon.peer.pid),
            )
        },
    )
    .map_err(AppError::from)
}

/// `daemon status` of a daemon that gives none: its lines (the tail of its log with them) and its
/// `daemon` object.
fn silent_report(
    pid: u32,
    data_dir: &str,
    log: &std::path::Path,
    tail: Option<Vec<String>>,
) -> (Vec<String>, serde_json::Value) {
    let mut lines = vec![messages::daemon_silent(pid, data_dir)];
    lines.extend(tail.iter().flatten().cloned());
    let object = json!({
        "running": true,
        "answers": false,
        "state": STARTING_OR_ENDING,
        "pid": pid,
        "log": log.to_string_lossy(),
        "log_tail": tail,
    });
    (lines, object)
}

/// The word `--json` carries for a daemon that gives no status.
pub const STARTING_OR_ENDING: &str = "starting_or_ending";

/// `daemon status`: what the daemon is, and, with `log`, the tail of its log.
pub fn status(loaded: &Loaded, log: Option<usize>, out: &Output) -> Result<(), AppError> {
    let data_dir = places(loaded)?.1;
    let (daemon, status) = match look_once(loaded, Gone::Say)? {
        Looked::None => {
            out.line(messages::daemon_none_for(&data_dir.to_string_lossy()));
            out.value(&json!({ "daemon": { "running": false } }));
            return Ok(());
        }
        Looked::Silent(pid) => {
            let path = crate::daemon::log::log_path(&data_dir);
            let tail = log.map(|n| crate::daemon::log::tail(&path, n));
            let (lines, object) = silent_report(pid, &data_dir.to_string_lossy(), &path, tail);
            for line in lines {
                out.line(line);
            }
            out.value(&json!({ "daemon": object }));
            return Ok(());
        }
        Looked::Refuses(daemon) => return Err(daemon.refusal().error()),
        Looked::Serves(daemon, status) => (daemon, status),
    };
    drop(daemon);
    let mine = wire::config_hash(loaded.path.as_deref());
    for line in messages::daemon_status_lines(&status, mine == status.config_hash) {
        out.line(line);
    }
    let tail = log.map(|n| crate::daemon::log::tail(std::path::Path::new(&status.log), n));
    for line in tail.iter().flatten() {
        out.line(line);
    }
    out.value(&json!({ "daemon": daemon_json(&status, mine == status.config_hash, tail) }));
    Ok(())
}

/// The status as `--json` shows it.
pub fn daemon_json(
    status: &DaemonStatus,
    same_configuration: bool,
    tail: Option<Vec<String>>,
) -> serde_json::Value {
    let mut daemon = json!({
        "running": true,
        "pid": status.pid,
        "version": status.runtime_version,
        "started_at": status.started_at,
        "uptime_secs": status.uptime_secs,
        "socket": status.socket,
        "config_hash": status.config_hash,
        "same_configuration": same_configuration,
        "clients": status.clients,
        "connections": status.connections,
        "running_tasks": status.running,
        "queued": status.queued.iter().map(|(id, line)| json!({
            "task_id": id,
            "behind": line.behind,
            "running_since": line.running_since,
        })).collect::<Vec<_>>(),
        "waiting_user": status.waiting_user,
        "log": status.log,
        "idle_secs": status.idle_secs,
        "log_tail": tail,
    });
    // Present only when a task is stalled, as in a stop's report (handoff 018b-9).
    if !status.stalled.is_empty() {
        daemon["stalled"] = json!(status.stalled);
    }
    daemon
}

/// What `status` finds of the daemon of this data directory (external design §19.5; REQ-ARCH-009).
#[derive(Clone, Debug, Default)]
pub struct Mode {
    /// The daemon that serves this data directory, with what `daemon status` says first; `None`:
    /// embedded, or [`Mode::silent`].
    pub daemon: Option<DaemonStatus>,
    /// The process of a daemon that holds this data directory and gives no status: it is
    /// starting or ending.
    pub silent: Option<u32>,
    /// Why a daemon that is there could not be reached, when that is not "there is none".
    pub trouble: Option<String>,
    /// A daemon that serves this data directory and would refuse this client's requests that
    /// change state (handoff 018a-4): the sixth reason of `status`'s headline.
    pub differs: Option<DaemonDiffers>,
}

/// How the daemon behind `daemon` differs from this client, when its hello would refuse what
/// changes state: the version (which refuses every request but `stop`), the configuration file's
/// hash, or the keyed hash of a secret. Found as `daemon status` finds "this file differs" and as
/// the hello finds a version, from what the hellos already said: no request of its own. A daemon
/// that refuses for another reason (it is stopping, or the client is in its own tree) does not
/// differ.
fn difference(daemon: &Daemon) -> Option<DaemonDiffers> {
    let this = crate::daemon::wire::runtime_version();
    let found = if daemon.hello.runtime_version != this {
        Difference::Version {
            daemon: daemon.hello.runtime_version.clone(),
            this: this.to_owned(),
        }
    } else {
        let refusal = daemon.answer.writes_refused.as_ref()?;
        match refusal.kind {
            wire::RefusalKind::Configuration => Difference::Configuration,
            wire::RefusalKind::Secret => Difference::Secret {
                reference: refusal.reference.clone(),
            },
            _ => return None,
        }
    };
    Some(DaemonDiffers {
        pid: daemon.peer.pid,
        difference: found,
    })
}

/// The mode `status` says (external design §19.5; REQ-ARCH-009): the daemon that serves this data
/// directory, with what `daemon status` says first, or none (embedded). A daemon that cannot be
/// reached for a reason that is not "there is none" (a directory that is not the user's own, a
/// refusal) is said, and the mode is embedded: `status` is a diagnosis and does not stop at it.
/// A daemon that would refuse this client's requests that change state is named in
/// [`Mode::differs`], whether or not what only reads is served.
pub fn mode(loaded: &Loaded) -> Mode {
    match look_once(loaded, Gone::Say) {
        Ok(Looked::None) => Mode::default(),
        Ok(Looked::Silent(pid)) => Mode {
            silent: Some(pid),
            ..Mode::default()
        },
        Ok(Looked::Refuses(daemon)) => Mode {
            trouble: Some(daemon.refusal().shown()),
            differs: difference(&daemon),
            ..Mode::default()
        },
        Ok(Looked::Serves(daemon, status)) => Mode {
            differs: difference(&daemon),
            daemon: Some(*status),
            ..Mode::default()
        },
        Err(e) => Mode {
            trouble: Some(e.to_string()),
            ..Mode::default()
        },
    }
}

#[cfg(test)]
mod tests;
