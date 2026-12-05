//! Reaching the daemon, from a client (external design §19.5; REQ-SEC-016, REQ-CLI-008).
//!
//! A client finds the daemon by its socket (on Windows, its pipe), and sends nothing before it has
//! checked: on Unix the registry's directory (the user's own, mode 0700, not a link) and the
//! socket's file (the user's own socket, mode 0600); on both the process at the other end (the
//! user's own: a daemon of another user, or a server that squats the pipe's name, is refused before
//! the client says a word). Then the hellos: the daemon's first, the client's
//! after it, with the keyed hash of each secret under the daemon's salt, and the daemon's answer.
//!
//! **A daemon that ends.** A daemon that ends removes its socket before it closes its listener,
//! so a client that it dropped without a word finds the socket gone from its path (or another in
//! its place): there is no daemon there. A daemon that refused the client keeps its socket, and
//! what answered there did not greet.
//!
//! **A dead daemon.** A socket that refuses the connection, or does not answer within LIM-O14,
//! while the store's lock is free, is a daemon that is gone, and the client says so once. With
//! the lock held the daemon is starting, or is another runtime. **Looking removes nothing:** the
//! lock was only looked at, and a daemon that takes it a moment later places its socket at the
//! same path. The stale socket is removed by who holds the store's lock: the next daemon, or an
//! embedded command that writes ([`remove_stale_socket`]).

use crate::app::AppError;
use crate::config::Loaded;
use crate::daemon::plat::{self, Peer, SocketError, Stream};
use crate::daemon::wire::{self, ClientHello, DaemonHello, HelloAnswer};
use mimlys_core::limits::LIM_O14_DAEMON_CONNECT_MS;
use mimlys_exec::frame::FrameError;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A connection that has greeted: the daemon's hello and its answer to the client's.
pub struct Daemon {
    /// The connection, with no timeout set.
    pub stream: Stream,
    /// What the daemon said first.
    pub hello: DaemonHello,
    /// What it answered to this client's hello.
    pub answer: HelloAnswer,
    /// The daemon's process, as the system reports it.
    pub peer: Peer,
    /// The socket (on Windows, the pipe's name).
    pub socket: PathBuf,
}

impl Daemon {
    /// Whether this client and this daemon talk: they are of one runtime version and the daemon
    /// accepted the connection. A connection that is not usable can still `stop` the daemon.
    pub fn usable(&self) -> bool {
        self.answer.accepted && self.hello.runtime_version == crate::daemon::wire::runtime_version()
    }

    /// Why this client cannot use the daemon, when [`Daemon::usable`] is false: the daemon's own
    /// refusal, or, for a daemon of another version (which refuses everything but `stop`), the
    /// refusal of the versions, whatever else it said.
    pub fn refusal(&self) -> wire::Refusal {
        match &self.answer.refusal {
            Some(refusal)
                if self.hello.runtime_version == crate::daemon::wire::runtime_version() =>
            {
                refusal.clone()
            }
            _ => wire::Refusal {
                kind: wire::RefusalKind::Version,
                message: crate::messages::daemon_version_refused(
                    crate::daemon::wire::runtime_version(),
                    &self.hello.runtime_version,
                ),
                reference: None,
            },
        }
    }
}

/// What looking for a daemon found.
pub enum Reach {
    /// There is none: no directory, no socket.
    None,
    /// There was a socket and no daemon behind it, the store's lock free: the client says
    /// `daemon not running` once. The socket is left where it is.
    Dead,
    /// A socket that does not answer, the store's lock held: a daemon that is starting, or
    /// another runtime.
    Unready,
    /// A daemon, greeted.
    Daemon(Box<Daemon>),
}

/// Why a daemon could not be reached though there may be one.
#[derive(Debug)]
pub enum ReachError {
    /// The directory, the socket or the peer is not the user's own, or the path does not fit.
    Socket(SocketError),
    /// What answered did not greet as a mimlys daemon does.
    Hello(String),
    /// What was connected to said nothing of its greeting within LIM-O14: it is there and does
    /// not answer, which is not to answer otherwise.
    NoAnswer(String),
}

impl std::fmt::Display for ReachError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReachError::Socket(e) => write!(f, "{e}"),
            ReachError::Hello(why) | ReachError::NoAnswer(why) => {
                write!(f, "{}", crate::messages::daemon_hello_failed(why))
            }
        }
    }
}

impl std::error::Error for ReachError {}

impl ReachError {
    /// Whether mimlys refused on purpose: a place or a peer that is not the user's own.
    pub fn is_refusal(&self) -> bool {
        matches!(self, ReachError::Socket(e)
            if e.refused_place().is_some() || e.refused_peer().is_some())
    }
}

/// What a daemon that cannot be reached is to a command (handoff 018a-4): the registry's
/// directory or the socket's file that fails the client's own check is a place that mimlys refuses
/// on purpose (`denied`, `untrusted_place`, naming it), recognized by the type of the refusal;
/// a process of another account at the daemon's address is refused on purpose too (`denied`,
/// `untrusted_peer`; a restart does not change it; handoff 018a-5); everything else (a system
/// failure at the socket, what answered did not greet as a daemon) is a daemon this client cannot
/// use (`unavailable`, `daemon`).
impl From<ReachError> for AppError {
    fn from(error: ReachError) -> Self {
        if let ReachError::Socket(socket) = &error
            && let Some(path) = socket.refused_place()
        {
            return AppError::untrusted(&mimlys_exec::confine::UntrustedPlace {
                path: path.to_owned(),
                detail: error.to_string(),
            });
        }
        if let ReachError::Socket(socket) = &error
            && let Some(account) = socket.refused_peer()
        {
            return AppError::UntrustedPeer {
                detail: crate::messages::daemon_peer_refused(&account),
            };
        }
        AppError::daemon_unusable(error.to_string())
    }
}

/// How a connect ended.
enum Connected {
    Stream(Stream, Peer),
    /// Refused, or not answered within LIM-O14: nobody is there.
    Silent,
    /// Connected, and the peer had closed before its credentials could be read (macOS; Linux
    /// gives them still, and reads the end of the stream at the greeting). Nothing was sent.
    #[cfg(unix)]
    Gone,
    /// There is no pipe of that name (Windows: a pipe lasts as long as its process, so a name that
    /// is not there is no daemon, and there is no stale socket to remove).
    #[cfg(windows)]
    Absent,
    Refused(SocketError),
}

/// Connects to the pipe within LIM-O14 and reads the server's process: the client sends nothing to a
/// server that is not the user's own.
#[cfg(windows)]
fn connect(path: &Path) -> Connected {
    let within = Duration::from_millis(LIM_O14_DAEMON_CONNECT_MS);
    match Stream::connect(&path.to_string_lossy(), within) {
        Ok(stream) => match Peer::admit(&stream) {
            Ok(peer) => Connected::Stream(stream, peer),
            Err(e) => Connected::Refused(e),
        },
        Err(e) => match e.kind() {
            std::io::ErrorKind::NotFound => Connected::Absent,
            // Every instance stayed busy for LIM-O14: nobody answers.
            std::io::ErrorKind::TimedOut => Connected::Silent,
            kind => Connected::Refused(SocketError::Io {
                what: "connecting to the daemon",
                kind,
            }),
        },
    }
}

/// The test seam of a peer that has closed before its credentials are read (handoff 018g-2):
/// with `MIMLYS_CONNECT_AWAITS_PEER=<file>`, a client, **in a build with `debug_assertions` on
/// only**, writes the file once it is connected and then waits until the other end has sent
/// something or closed (at most 60 s), so that a daemon that refuses it has closed by the time
/// it looks. Nothing is read.
#[cfg(unix)]
pub const AWAITS_PEER_ENV: &str = "MIMLYS_CONNECT_AWAITS_PEER";

/// Connects to the socket within LIM-O14 and reads the peer's credentials. The tokio runtime of
/// one thread makes the connection, so that the call is made from anywhere (inside an executor,
/// or none).
#[cfg(unix)]
fn connect(path: &Path) -> Connected {
    let path = path.to_owned();
    let work = std::thread::Builder::new()
        .name("daemon-connect".into())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return Connected::Silent;
            };
            runtime.block_on(async {
                let wait = Duration::from_millis(LIM_O14_DAEMON_CONNECT_MS);
                let stream = match tokio::time::timeout(
                    wait,
                    tokio::net::UnixStream::connect(&path),
                )
                .await
                {
                    Ok(Ok(stream)) => stream,
                    Ok(Err(e)) => {
                        return match e.kind() {
                            std::io::ErrorKind::ConnectionRefused
                            | std::io::ErrorKind::NotFound => Connected::Silent,
                            kind => Connected::Refused(SocketError::Io {
                                what: "connecting to the daemon",
                                kind,
                            }),
                        };
                    }
                    Err(_) => return Connected::Silent,
                };
                if cfg!(debug_assertions)
                    && let Some(marker) = std::env::var_os(AWAITS_PEER_ENV)
                    && std::fs::write(marker, b"connected").is_ok()
                {
                    let _ = tokio::time::timeout(Duration::from_secs(60), stream.readable()).await;
                }
                let cred = match stream.peer_cred() {
                    Ok(cred) => cred,
                    // Closed already: it cannot be checked, so nothing is sent to it.
                    Err(e) if plat::is_peer_gone_before_its_credentials(&e) => {
                        return Connected::Gone;
                    }
                    Err(e) => {
                        return Connected::Refused(SocketError::Io {
                            what: "reading the daemon's credentials",
                            kind: e.kind(),
                        });
                    }
                };
                // The client sends nothing to a daemon of another user.
                let peer = match Peer::admit(&cred) {
                    Ok(peer) => peer,
                    Err(e) => return Connected::Refused(e),
                };
                match stream.into_std() {
                    Ok(std) if plat::set_nonblocking(&std, false).is_ok() => {
                        Connected::Stream(std, peer)
                    }
                    _ => Connected::Silent,
                }
            })
        });
    match work.map(std::thread::JoinHandle::join) {
        Ok(Ok(connected)) => connected,
        _ => Connected::Silent,
    }
}

fn hello_error(error: &FrameError) -> ReachError {
    use std::io::ErrorKind::{TimedOut, WouldBlock};
    match error {
        // A read or write that its timeout ended: `WouldBlock` on Unix, `TimedOut` of a pipe.
        FrameError::Io(e) if matches!(e.kind(), TimedOut | WouldBlock) => {
            ReachError::NoAnswer(error.to_string())
        }
        _ => ReachError::Hello(error.to_string()),
    }
}

/// The greeting, on a connection that was checked: the daemon's hello, the client's, the answer.
fn greet(
    mut stream: Stream,
    peer: Peer,
    socket: PathBuf,
    loaded: &Loaded,
) -> Result<Daemon, ReachError> {
    let timeout = Some(Duration::from_millis(LIM_O14_DAEMON_CONNECT_MS));
    let io = |e: std::io::Error| ReachError::Hello(e.to_string());
    plat::set_timeouts(&stream, timeout, timeout).map_err(io)?;
    let hello: DaemonHello = wire::read(&mut stream).map_err(|e| hello_error(&e))?;
    if hello.protocol != wire::PROTOCOL || hello.hello_version != wire::HELLO_VERSION {
        return Err(ReachError::Hello(format!(
            "it says {} {}, not {} {}",
            hello.protocol,
            hello.hello_version,
            wire::PROTOCOL,
            wire::HELLO_VERSION
        )));
    }
    let secrets = loaded
        .secrets
        .iter()
        .map(|(name, value)| (name.clone(), wire::keyed_hash(&hello.salt, name, value)))
        .collect();
    wire::write(
        &mut stream,
        &ClientHello {
            runtime_version: crate::daemon::wire::runtime_version().to_owned(),
            config_hash: wire::config_hash(loaded.path.as_deref()),
            secrets,
        },
    )
    .map_err(|e| hello_error(&e))?;
    let answer: HelloAnswer = wire::read(&mut stream).map_err(|e| hello_error(&e))?;
    // Clearing the timeouts is a courtesy: a daemon that refused this client has closed its end
    // already (a peer that has gone is no fault of the option: `socket::set_timeouts`).
    let _ = plat::set_timeouts(&stream, None, None);
    Ok(Daemon {
        stream,
        hello,
        answer,
        peer,
        socket,
    })
}

/// Where the daemon of `data_dir` would be, checked as far as a client may before it connects:
/// `None` when there can be no daemon (no data directory; on Unix, no socket, and a path that does
/// not fit the platform's limit holds none either).
#[cfg(unix)]
fn locate(run_dir: &Path, data_dir: &Path) -> Result<Option<PathBuf>, ReachError> {
    // Where the socket would be. A path that does not fit the platform's limit holds no socket
    // (the daemon could not bind one there): there is no daemon, and a command that only looks
    // for one goes on; `daemon start` says why it cannot start one there.
    let path = match plat::socket_path(run_dir, data_dir) {
        Ok(Some(path)) => path,
        Ok(None) | Err(SocketError::PathTooLong { .. }) => return Ok(None),
        Err(e) => return Err(ReachError::Socket(e)),
    };
    // No socket, no daemon, and nothing of the directory is used. A socket that is there is
    // looked at, and so is its directory, before anything is sent (REQ-SEC-016).
    match std::fs::symlink_metadata(&path) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(ReachError::Socket(SocketError::Io {
                what: "looking at the socket",
                kind: e.kind(),
            }));
        }
    }
    plat::check_directory(run_dir).map_err(ReachError::Socket)?;
    let checked = plat::check_socket_file(&path);
    still_there(checked, path)
}

/// The socket's file as its check left it. One that is missing was removed after it was seen, by
/// a daemon that ended just then: there is no daemon (external design §19.5).
#[cfg(unix)]
fn still_there(
    checked: Result<(), SocketError>,
    path: PathBuf,
) -> Result<Option<PathBuf>, ReachError> {
    match checked {
        Ok(()) => Ok(Some(path)),
        Err(SocketError::File {
            fault: crate::daemon::socket::Fault::Missing,
            ..
        }) => Ok(None),
        Err(e) => Err(ReachError::Socket(e)),
    }
}

/// Which file is at the socket's path: its inode and the time it was made.
#[cfg(unix)]
fn socket_file(path: &Path) -> Option<(u64, u64, i64, i64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path)
        .ok()
        .map(|m| (m.dev(), m.ino(), m.mtime(), m.mtime_nsec()))
}

/// A pipe has no file to look at: its name is taken to be there still.
#[cfg(windows)]
fn socket_file(_path: &Path) -> Option<()> {
    Some(())
}

/// What a look came to, once it is known whether the daemon it met is still at its address
/// (external design §19.5, "A daemon met while it ends"). **A look that failed, with the socket
/// gone from the path or another in its place, met a daemon that ended:** there is none there.
/// What mimlys refuses on purpose stays refused, and with the socket still there everything stays
/// as it was found. Nothing of a request has been sent when this is asked.
fn unless_it_has_gone(
    found: Result<Reach, ReachError>,
    gone: impl FnOnce() -> bool,
) -> Result<Reach, ReachError> {
    let failed = match &found {
        Ok(Reach::Dead | Reach::Unready) => true,
        Err(e) => !e.is_refusal(),
        Ok(Reach::None | Reach::Daemon(_)) => false,
    };
    if failed && gone() {
        return Ok(Reach::None);
    }
    found
}

/// Where the daemon of `data_dir` would be: its pipe, named from the user's SID and the data
/// directory. There is no file to look at: the connect says whether the pipe is there.
#[cfg(windows)]
fn locate(_run_dir: &Path, data_dir: &Path) -> Result<Option<PathBuf>, ReachError> {
    plat::pipe_name(data_dir)
        .map(|name| name.map(PathBuf::from))
        .map_err(ReachError::Socket)
}

/// Looks for the daemon of `data_dir` in the registry's directory `run_dir`, and greets it. It
/// removes nothing (external design §19.5).
pub fn reach(run_dir: &Path, data_dir: &Path, loaded: &Loaded) -> Result<Reach, ReachError> {
    let Some(path) = locate(run_dir, data_dir)? else {
        return Ok(Reach::None);
    };
    let was = socket_file(&path);
    let found = reach_at(path.clone(), data_dir, loaded);
    unless_it_has_gone(found, || has_gone(socket_file(&path), &was))
}

/// Whether the socket that was met (`was`) is no longer at its path: nothing is there (`now`), or
/// another file.
fn has_gone<F: PartialEq>(now: Option<F>, was: &Option<F>) -> bool {
    now.is_none_or(|now| was.as_ref() != Some(&now))
}

/// Connects to the daemon at `path` and greets it.
fn reach_at(path: PathBuf, data_dir: &Path, loaded: &Loaded) -> Result<Reach, ReachError> {
    match connect(&path) {
        Connected::Stream(stream, peer) => {
            greet(stream, peer, path, loaded).map(|d| Reach::Daemon(Box::new(d)))
        }
        Connected::Refused(e) => Err(ReachError::Socket(e)),
        // One event, one outcome (external design §19.5): what Linux reads of a daemon that
        // closed without a word is the end of the stream where its hello should be.
        #[cfg(unix)]
        Connected::Gone => Err(hello_error(&FrameError::Eof)),
        #[cfg(windows)]
        Connected::Absent => Ok(Reach::None),
        Connected::Silent => {
            // With the store's lock free nobody holds the store: the daemon is gone.
            let free = mimlys_persist::open_read_only(data_dir)
                .map(|store| store.probe_lock() == mimlys_persist::LockState::Free)
                .unwrap_or(false);
            if !free {
                return Ok(Reach::Unready);
            }
            Ok(Reach::Dead)
        }
    }
}

/// Removes the socket a dead daemon left. **Only for a caller that holds the store's lock:** no
/// daemon of this store lives then, and none can place its socket until the lock is released, so
/// what is at the socket's path is nobody's (external design §19.5). A directory that fails the
/// client's check is not used. A failure leaves the file for the next one; the command goes on.
#[cfg(unix)]
pub fn remove_stale_socket(run_dir: &Path, data_dir: &Path) {
    let Ok(Some(path)) = plat::socket_path(run_dir, data_dir) else {
        return;
    };
    if plat::check_directory(run_dir).is_ok() {
        let _ = std::fs::remove_file(path);
    }
}

/// A pipe lasts as long as its process: a dead daemon leaves nothing to remove.
#[cfg(windows)]
pub fn remove_stale_socket(_run_dir: &Path, _data_dir: &Path) {}

#[cfg(all(test, unix))]
mod tests;

/// What a refused peer is to a command, on every platform: a pipe held by another account is not
/// easy to make on a runner, so the classification of the refusal the system's check makes is held
/// here, with the binary-level test beside it (`daemon_lifecycle`, through the seam that makes the
/// client take itself for another user).
#[cfg(test)]
mod classification {
    use super::*;

    fn peer() -> SocketError {
        #[cfg(unix)]
        return SocketError::Peer { uid: 4242 };
        #[cfg(windows)]
        return SocketError::Peer {
            user: "S-1-5-21-1-2-3-4".to_owned(),
        };
    }

    /// External design §18 (handoff 018a-5): a process of another account at the daemon's address
    /// is `denied`, `untrusted_peer`, names the account the system gave, and offers no `mimlys
    /// daemon restart`; a failure of the system at the socket is still a daemon this client cannot
    /// use. (`mutation: untrusted_peer offered daemon restart`)
    #[test]
    fn req_cli_010_a_refused_peer_is_denied_untrusted_peer_on_every_platform() {
        let error = AppError::from(ReachError::Socket(peer()));
        assert_eq!(error.kind(), "denied", "{error}");
        assert_eq!(error.component(), None);
        assert_eq!(
            error.to_json()["error"]["detail"],
            serde_json::json!({ "reason": "untrusted_peer" })
        );
        let message = error.to_string();
        let account = peer().refused_peer().expect("the account");
        assert!(message.contains(&account), "{message}");
        assert!(
            !message.contains("daemon restart") && !message.contains("daemon status"),
            "{message}"
        );
        let system = AppError::from(ReachError::Socket(SocketError::Io {
            what: "connecting to the daemon",
            kind: std::io::ErrorKind::PermissionDenied,
        }));
        assert_eq!(system.kind(), "unavailable", "{system}");
        assert_eq!(system.component().as_deref(), Some("daemon"));
    }
}
