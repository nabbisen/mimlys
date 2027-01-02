//! What a client and the daemon say to each other (external design §19.5; REQ-SEC-016).
//!
//! A connection opens with **two hellos and an answer**, then carries requests. Every frame is a
//! length-prefixed JSON object (`mimlys_exec::frame`, the worker's framing) whose `version` is
//! [`FRAME_VERSION`], and **that number never changes**, so that a client of any release can read
//! the daemon's hello, send its own and `stop`. The shapes of the three hello frames and of
//! `stop` and its answer are **fixed for every version** (the tests of this module fail when a
//! field is renamed or removed); the requests after them are the runtime's own, and a client and
//! a daemon of different versions never exchange them (the hello refuses first).

use mimlys_core::api::{Envelope, Line, Notice, Response};
use mimlys_core::ids::{RequestId, TaskId};
use mimlys_core::limits::LIM_O22_DAEMON_FRAME_BYTES;
use mimlys_core::runtime::RuntimeError;
use mimlys_exec::frame::{FrameError, read_frame_versioned, write_frame_versioned};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// The protocol's name, the first thing a daemon says.
pub const PROTOCOL: &str = "mimlys-daemon";
/// The hello's version: the shape of the first three frames, never changed.
pub const HELLO_VERSION: u32 = 1;
/// The test seam of the version check: `MIMLYS_PRETEND_VERSION` names the runtime version this
/// process says it is **to a daemon or a client** (a debug build only, as `MIMLYS_RUN_DIR` is),
/// so that a test makes a peer of another version without another build.
pub const PRETEND_VERSION_ENV: &str = "MIMLYS_PRETEND_VERSION";

/// The runtime version this process speaks as: its own, or, in a debug build, the seam's.
pub fn runtime_version() -> &'static str {
    static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    VERSION
        .get_or_init(|| {
            std::env::var(PRETEND_VERSION_ENV)
                .ok()
                .filter(|v| cfg!(debug_assertions) && !v.is_empty())
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned())
        })
        .as_str()
}

/// The `version` every frame of the daemon's protocol carries, never changed.
pub const FRAME_VERSION: u32 = 1;
/// The largest frame either side accepts (LIM-O22).
pub const FRAME_LIMIT: usize = LIM_O22_DAEMON_FRAME_BYTES;

/// Writes one frame of the daemon's protocol.
pub fn write<T: Serialize>(out: &mut impl std::io::Write, body: &T) -> Result<(), FrameError> {
    write_frame_versioned(out, FRAME_VERSION, body, FRAME_LIMIT)
}

/// Reads one frame of the daemon's protocol.
pub fn read<T: serde::de::DeserializeOwned>(
    input: &mut impl std::io::Read,
) -> Result<T, FrameError> {
    read_frame_versioned(input, FRAME_VERSION, FRAME_LIMIT)
}

/// The first frame, from the daemon: who it is, what it runs and what it read, and a salt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonHello {
    /// [`PROTOCOL`].
    pub protocol: String,
    /// [`HELLO_VERSION`].
    pub hello_version: u32,
    /// The runtime's version (`CARGO_PKG_VERSION`).
    pub runtime_version: String,
    /// The hash of the configuration file the daemon read at its start ([`config_hash`]).
    pub config_hash: String,
    /// A random salt, hex, new for every connection: the key of the secrets' hashes.
    pub salt: String,
}

/// The second frame, from the client, sent after it has checked the daemon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientHello {
    /// The runtime's version of the client.
    pub runtime_version: String,
    /// The hash of the client's own configuration file.
    pub config_hash: String,
    /// For each `env:` reference of the client's configuration (its name, as the configuration
    /// names it), a keyed hash of its own value under the daemon's salt ([`keyed_hash`]). A value
    /// is never sent.
    pub secrets: BTreeMap<String, String>,
}

/// Why a daemon refuses, as a word. **Read tolerantly:** a client of any release reads the answer
/// of a daemon of any release, so a word it does not know (a newer daemon's) is
/// [`RefusalKind::Unknown`], and the answer is read whole; it never fails to read the frame
/// (REQ-MAIN-006's rule, applied to the hello; external design §19.5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum RefusalKind {
    /// Another runtime version.
    Version,
    /// A configuration file that hashes differently (state-changing requests only).
    Configuration,
    /// A secret whose value differs (state-changing requests only).
    Secret,
    /// A peer of the daemon's own tree.
    OwnTree,
    /// A peer whose process id the system did not give: the daemon cannot tell its own tree from
    /// it (REQ-SEC-016). Added in 014c-5; neither Linux nor macOS ever gives rise to it.
    NoPeerPid,
    /// The daemon is stopping.
    Stopping,
    /// A word this client does not know: the daemon's own message says why.
    Unknown(String),
}

impl RefusalKind {
    /// The word on the wire.
    pub fn word(&self) -> &str {
        match self {
            Self::Version => "version",
            Self::Configuration => "configuration",
            Self::Secret => "secret",
            Self::OwnTree => "own_tree",
            Self::NoPeerPid => "no_peer_pid",
            Self::Stopping => "stopping",
            Self::Unknown(word) => word,
        }
    }
}

impl From<String> for RefusalKind {
    fn from(word: String) -> Self {
        match word.as_str() {
            "version" => Self::Version,
            "configuration" => Self::Configuration,
            "secret" => Self::Secret,
            "own_tree" => Self::OwnTree,
            "no_peer_pid" => Self::NoPeerPid,
            "stopping" => Self::Stopping,
            _ => Self::Unknown(word),
        }
    }
}

impl From<RefusalKind> for String {
    fn from(kind: RefusalKind) -> Self {
        match kind {
            RefusalKind::Unknown(word) => word,
            known => known.word().to_owned(),
        }
    }
}

/// A refusal, as the daemon says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    /// Why.
    pub kind: RefusalKind,
    /// The words, as external design §20 gives them.
    pub message: String,
    /// The reference a secret refusal names; never its value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

impl Refusal {
    /// What a client makes of this refusal as an error. A refusal that the daemon makes on purpose,
    /// for safety, and that a restart does not change (a request of its own tree, a peer whose
    /// process id the system did not give) is `denied`, with `detail.reason` the word that
    /// `daemon.refused` records and no command to run (handoff 018a-5, REQ-SEC-016). Every other
    /// refusal is a daemon this client cannot use: `unavailable`, `daemon`, naming the command that
    /// helps (handoff 018a-4). Decided by the refusal's typed kind, never by its words.
    pub fn error(&self) -> crate::app::AppError {
        crate::app::AppError::Runtime(self.runtime_error())
    }

    /// [`Refusal::error`] as the runtime's error, for the answer to a request.
    pub fn runtime_error(&self) -> RuntimeError {
        match self.kind {
            RefusalKind::OwnTree | RefusalKind::NoPeerPid => RuntimeError::DaemonRefused {
                reason: self.kind.word().to_owned(),
                detail: self.message.clone(),
            },
            _ => RuntimeError::DaemonUnusable {
                detail: crate::messages::daemon_unusable(&self.shown()),
            },
        }
    }

    /// What a client shows: the daemon's message, and, when the kind is a word this client does
    /// not know, the word beside it. The refusal is refused as any is.
    pub fn shown(&self) -> String {
        match &self.kind {
            RefusalKind::Unknown(word) => {
                crate::messages::daemon_refused_for_another_reason(word, &self.message)
            }
            _ => self.message.clone(),
        }
    }
}

/// The third frame, from the daemon: whether the connection goes on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloAnswer {
    /// The connection carries requests. When it does not, the only request the daemon reads is
    /// [`Request::Stop`], whatever the versions.
    pub accepted: bool,
    /// Why not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<Refusal>,
    /// Why state-changing requests of this connection are refused, when they are. Readers are not
    /// affected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writes_refused: Option<Refusal>,
}

/// What a client asks after the hellos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    /// **Fixed for every version.** Stop: running tasks pause at their boundary, the daemon lists
    /// them and exits. The one request a connection that was not accepted may make.
    Stop,
    /// A request of the control API (external design §4).
    Control {
        /// The envelope; the daemon replaces its session with the one it verified.
        envelope: Box<Envelope>,
    },
    /// A follower of the task begins: the driver takes it if it is running.
    Attach {
        /// The task.
        task_id: TaskId,
    },
    /// The error of the step that failed for this task, kept until a decision hands the task over
    /// again (every follower reads it).
    Failure {
        /// The task.
        task_id: TaskId,
    },
    /// What the task waits in line for, if it does.
    Queue {
        /// The task.
        task_id: TaskId,
    },
    /// This connection is told, by a frame, whenever something changed that a follower should
    /// look at. It reads nothing more.
    Subscribe,
    /// The daemon's status.
    Status,
    /// Probe one backend's model (`mimlys model probe`, REQ-MDL-011), on the daemon's own store:
    /// the probe builds a runtime of its own over the store, which only the process that holds the
    /// store's lock may do (REQ-PERS-014). The answer is [`Reply::Probed`]. The connection stays
    /// open while it runs, and the client may send [`Request::StopProbe`] on it.
    Probe {
        /// The backend, by its name in the configuration.
        backend: String,
    },
    /// A stop signal reached the client that asked for a probe: the daemon makes it its own, as
    /// the signal of a command does (REQ-CLI-005). Sent once for each signal, on the probe's
    /// connection; a connection that ends has the same effect as the first.
    StopProbe,
    /// `mimlys toolchain grant`, `revoke` and `revoke --all` (REQ-CONF-008), run by the daemon:
    /// the machine's permissions are written by its process, which is the user's, and its record
    /// of them by its own handle on the store's directory (handoff 014d-5). The client has
    /// resolved the path and asked the user; the daemon checks again what it is asked. The answer
    /// is [`Reply::Toolchain`]. **A request sent once more under the same id** (after a connection
    /// broke) **is answered with what the first one did**, and nothing is applied twice.
    Toolchain {
        /// The id the client sends the request under, and again if it sends it once more.
        request_id: RequestId,
        /// What is asked.
        what: ToolchainRequest,
    },
}

/// What `toolchain grant|revoke` asks of the daemon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum ToolchainRequest {
    /// Give the container read access to a directory, and record it.
    Grant {
        /// The directory, as the client resolved it.
        path: String,
    },
    /// Take the container's entries off a directory, and drop its record.
    Revoke {
        /// The path, as the client resolved it.
        path: String,
    },
    /// Remove every permission mimlys or the user added, the profile and the record. The daemon
    /// cannot go on without them, so it **stops first, as `daemon stop` does**, and ends after the
    /// answer.
    RevokeAll,
}

impl ToolchainRequest {
    /// The request's name, as the test seam of the repeat after a break names it.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Grant { .. } => "toolchain_grant",
            Self::Revoke { .. } => "toolchain_revoke",
            Self::RevokeAll => "toolchain_revoke_all",
        }
    }
}

/// What a `toolchain` request came to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum ToolchainAnswer {
    /// This platform needs no permission: nothing was applied.
    NotNeeded,
    /// The directory carries the container's entry, recorded.
    Granted,
    /// The directory no longer carries it.
    Revoked {
        /// Whether it held an entry of the container (when it held none, nothing was written).
        held: bool,
    },
    /// `revoke --all` ran.
    RevokedAll {
        /// What it removed, and what it could not.
        outcome: Box<crate::toolchain::Outcome>,
        /// Where a daemon ran it: the daemon stopped first, and ends after this answer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stopped: Option<DaemonStopped>,
    },
}

/// A task that no step runs under a daemon: its step failed, it is `running` in the store, and the
/// next start of the daemon recovers it (external design §4, "A step that fails answers every
/// follower"; handoff 018b-8). **Additive:** a field of `stop`'s answer and of the daemon's status
/// that an earlier build neither wrote nor reads, read as none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StalledTask {
    /// The task.
    pub task_id: String,
    /// The failure of its step, in words.
    pub error: String,
}

impl From<mimlys_core::driver::Stalled> for StalledTask {
    fn from(stalled: mimlys_core::driver::Stalled) -> Self {
        Self {
            task_id: stalled.task_id.to_string(),
            error: stalled.error.to_string(),
        }
    }
}

/// What the stop that a daemon makes before `revoke --all` did, as `daemon stop` says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonStopped {
    /// The daemon's process.
    pub pid: u32,
    /// The tasks its stop paused.
    pub paused: Vec<String>,
    /// The tasks that waited in line and did not start.
    pub queued: Vec<String>,
    /// The tasks it could not pause: no step ran them (additive).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stalled: Vec<StalledTask>,
}

/// Why a `toolchain` request failed, as the daemon says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "failure", rename_all = "snake_case")]
pub enum ToolchainFailure {
    /// The lock of the directory's permissions is held by another runtime past LIM-O7.
    Held {
        /// The directory.
        dir: String,
    },
    /// The system will not give the directory's lock.
    LockUnavailable {
        /// The directory.
        dir: String,
        /// The system's error.
        system_error: String,
    },
    /// The daemon cannot take the request (it is stopping): the client's error is `unavailable`,
    /// `component: "daemon"`, with these words (handoff 018a-4).
    Unusable {
        /// Why, and the next step.
        detail: String,
    },
    /// Any other failure, in words, with the kind it has (handoff 018a-5).
    Other {
        /// What failed.
        detail: String,
        /// The error's kind, component and detail keys, beside its words. **Absent** (a daemon that
        /// said none): the client reads the failure as `internal`, as it read every one before the
        /// kind crossed.
        #[serde(flatten)]
        said: crate::app::Said,
    },
}

/// What the daemon answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "response", rename_all = "snake_case")]
pub enum Reply {
    /// **Fixed for every version.** The daemon stops: the tasks it paused, and the tasks that
    /// were queued and did not start, by id. It resumes none.
    Stopped {
        /// The daemon's process.
        pid: u32,
        /// The tasks paused at their boundary by this stop.
        paused: Vec<String>,
        /// The tasks that waited in line and did not start.
        queued: Vec<String>,
        /// The tasks it could not pause, because no step ran them (handoff 018b-8). **Additive,
        /// and absent when there are none**, so that the frame is what it always was then; an
        /// earlier client ignores it, and an earlier daemon's answer reads as none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        stalled: Vec<StalledTask>,
    },
    /// What a request waiting for the step in flight tells the user, before its answer.
    Notice {
        /// What.
        notice: Notice,
    },
    /// The answer to a control request.
    Control {
        /// The runtime's answer.
        answer: Box<Response>,
    },
    /// The answer to `attach`.
    Attached,
    /// The answer to `failure`.
    Failure {
        /// The step's error, as kept.
        error: Option<RuntimeError>,
    },
    /// The answer to `queue`.
    Queue {
        /// The line the task waits in.
        line: Option<Line>,
    },
    /// The answer to `subscribe`; frames of `changed` follow.
    Subscribed,
    /// Something changed that a follower should look at.
    Changed,
    /// The answer to `status`.
    Status {
        /// The daemon.
        status: Box<DaemonStatus>,
    },
    /// A request this connection may not make.
    Refused {
        /// Why.
        refusal: Refusal,
    },
    /// The answer to `probe`: how the probe ended, as it does in embedded mode (a class and its
    /// detail, or that the engine could not be reached, or what was not measured, or that it was
    /// stopped).
    Probed {
        /// How it ended.
        ended: Box<crate::probe::run::Ended>,
    },
    /// The answer to `probe` when the probe could not be run (the runtime refused, the scope could
    /// not be made): nothing is recorded, and what was made is removed.
    ProbeFailed {
        /// What failed.
        failure: ProbeFailure,
    },
    /// The answer to `toolchain`.
    Toolchain {
        /// What it came to.
        answer: Box<ToolchainAnswer>,
    },
    /// The answer to `toolchain` when it failed: nothing more was done than the message says.
    ToolchainFailed {
        /// What failed.
        failure: ToolchainFailure,
    },
}

/// Why a probe could not be run, as the daemon says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "failure", rename_all = "snake_case")]
pub enum ProbeFailure {
    /// The runtime refused (for example `conflict`: another task is running, LIM-X1).
    Runtime {
        /// The runtime's error.
        error: RuntimeError,
    },
    /// Any other failure of the probe, in words, with the kind it has (handoff 018a-5).
    Other {
        /// What failed.
        message: String,
        /// The error's kind, component and detail keys, beside its words. **Absent** (a daemon
        /// that said none): the client reads the failure as `internal`, as it read every one
        /// before the kind crossed.
        #[serde(flatten)]
        said: crate::app::Said,
    },
}

/// What `mimlys daemon status` says first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonStatus {
    /// The daemon's process.
    pub pid: u32,
    /// The runtime's version.
    pub runtime_version: String,
    /// When it started (RFC 3339, UTC).
    pub started_at: String,
    /// Seconds since.
    pub uptime_secs: u64,
    /// The socket.
    pub socket: String,
    /// The hash of the configuration it read.
    pub config_hash: String,
    /// Client **processes** connected now, counted by the peer's pid (the one that asks for this
    /// is one). A process holds several connections: a follower one that stays, a request its own
    /// for a moment. 014c-5: until then this counted connections.
    pub clients: u32,
    /// The connections open now, which those processes hold (additive: absent in what an earlier
    /// build wrote, read as none).
    #[serde(default)]
    pub connections: u32,
    /// Tasks `running` now.
    pub running: Vec<TaskId>,
    /// Tasks waiting in line, each with what it waits behind.
    pub queued: Vec<(TaskId, Line)>,
    /// Tasks waiting for the user.
    pub waiting_user: Vec<TaskId>,
    /// Tasks `running` in the store that no step runs: their step failed (handoff 018b-8). How
    /// `task show` and `task list` learn that a task is stalled, which the store does not say.
    /// Additive: absent in what an earlier build wrote, read as none.
    #[serde(default)]
    pub stalled: Vec<StalledTask>,
    /// The log file.
    pub log: String,
    /// The idle time after which it exits, in seconds; none for `never`.
    pub idle_secs: Option<u64>,
}

/// HMAC-SHA-256 (RFC 2104) of `message` under `key`, hex.
fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    const BLOCK: usize = 64;
    let mut block = [0u8; BLOCK];
    if key.len() > BLOCK {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(block.map(|b| b ^ 0x36));
    inner.update(message);
    let mut outer = Sha256::new();
    outer.update(block.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    hex(&outer.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The keyed hash of a secret: HMAC-SHA-256 under the connection's salt, of the reference's name
/// and its value, so that two values are compared and neither is sent (REQ-SEC-016).
pub fn keyed_hash(salt: &str, reference: &str, value: &str) -> String {
    let mut message = Vec::new();
    message.extend_from_slice(reference.as_bytes());
    message.push(0);
    message.extend_from_slice(value.as_bytes());
    hmac_sha256_hex(salt.as_bytes(), &message)
}

/// The hash of the configuration file at `path`, as bytes; a configuration with no file (the
/// built-in defaults) hashes as an empty file under its own word. A file that cannot be read
/// hashes as that fact, so that it differs from every file that can.
pub fn config_hash(path: Option<&std::path::Path>) -> String {
    let text = match path {
        None => b"mimlys-config:defaults".to_vec(),
        Some(p) => match std::fs::read(p) {
            Ok(bytes) => bytes,
            Err(e) => format!("mimlys-config:unreadable:{:?}", e.kind()).into_bytes(),
        },
    };
    hex(&Sha256::digest(&text))
}

/// The salt of one connection: 32 random bytes from the system's source, hex.
#[cfg(unix)]
pub fn new_salt() -> Result<String, std::io::Error> {
    use std::io::Read;
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(hex(&bytes))
}

/// The salt of one connection: 32 random bytes from the system's source, hex.
#[cfg(windows)]
pub fn new_salt() -> Result<String, std::io::Error> {
    let mut bytes = [0u8; 32];
    mimlys_exec::daemon_pipe::random_bytes(&mut bytes)?;
    Ok(hex(&bytes))
}

#[cfg(test)]
mod tests;
