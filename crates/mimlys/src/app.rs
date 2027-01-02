//! The process: configuration, data directory, store, recovery, runtime and
//! session (external design §19; RFC 010 deployment v1). One `App` per
//! command invocation; the store's lock keeps a second process out.

use crate::backends::{Backend, ConfiguredBackends};
use crate::client::Client;
use crate::config::{Config, ConfigError, Loaded};
use crate::workspace::LocalWorkspaces;
use mimlys_core::clock::SystemClock;
use mimlys_core::guard::Guarded;
use mimlys_core::ids::{IdSource, SystemIds, TaskId};
use mimlys_core::path::PlatformRules;
use mimlys_core::runtime::{Reader, Runtime, RuntimeDeps, RuntimeError, Session};
use mimlys_core::spi::{ModelBackend, Persistence, PersistenceError};
use mimlys_persist::recovery::{
    LeftAsIs, Recovered, RecoveredPromotion, RecoveryContext, recover_all_reporting,
    recover_blob_files, recover_deletions, recover_promotions, recover_snapshot_journals,
};
use mimlys_persist::sqlite::Store;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use crate::backends::BackendProbe;
mod read;
mod served;
pub use read::{HolderView, ReadApp, StoreState, StoreView, probe_confinement};

/// Anything a command can fail with (external design §18). Exit code 1.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AppError {
    /// The configuration is invalid.
    #[error("{0}")]
    Config(#[from] ConfigError),
    /// The control API refused.
    #[error("{0}")]
    Runtime(#[from] RuntimeError),
    /// The store failed.
    #[error("{0}")]
    Persistence(#[from] PersistenceError),
    /// The workspace refused or failed.
    #[error("{0}")]
    Workspace(#[from] mimlys_core::spi::WorkspaceError),
    /// A local failure outside the runtime, with the kind it has (RFC 018): there is no default,
    /// so a construction says whether the person must fix something, a component does not
    /// answer, or mimlys itself failed.
    #[error("{detail}")]
    Io {
        /// What failed.
        detail: String,
        /// Which of external design §18's kinds it is.
        fault: Fault,
    },
    /// The permissions of a directory could not be written because their
    /// lock was held by another runtime past LIM-O7 or could not be taken
    /// (Windows; REQ-CONF-008, external design §13.5). Expected, and
    /// retrying is the remedy: the kind is `unavailable`, not `internal`.
    #[error("{0}")]
    Permissions(#[from] mimlys_exec::confine::dacl_wait::Refusal),
    /// An interpreter download that failed after its retries (REQ-SBX-001,
    /// external design §12 and §18): expected on a flaky network, and the
    /// remedy is in the message (`--from FILE`), so the kind is `unavailable`,
    /// not `internal`.
    #[error("{0}")]
    Download(#[from] crate::download::DownloadError),
    /// A place that mimlys refuses to use on purpose, because it cannot be kept private to the user
    /// (another account's directory, a link where mimlys's own directory must be, a registry
    /// directory or a socket that fails the daemon's own check): `denied`, with
    /// `detail.reason: "untrusted_place"` and `detail.path` (external design §18; handoff
    /// 018a-4). Made only from a typed refusal, never from text ([`AppError::untrusted`]).
    #[error("{detail}")]
    UntrustedPlace {
        /// Why the place is refused, and what to do.
        detail: String,
        /// The place.
        path: PathBuf,
    },
    /// A process of another account is at the daemon's address (a daemon of another account, or a
    /// server that took the pipe's name): mimlys refuses to talk to it, on purpose, for safety, and
    /// a restart does not change it: `denied`, `detail.reason: "untrusted_peer"` (external design
    /// §18; handoff 018a-5). Made only from the typed refusal of the connection
    /// ([`crate::daemon::connect::ReachError`]), never from text.
    #[error("{detail}")]
    UntrustedPeer {
        /// Why the peer is refused, and that nothing was sent.
        detail: String,
    },
    /// An error that a daemon, or a daemon's process, said with its kind (external design §18;
    /// handoff 018a-5): the answer of a request that failed in the daemon, or the process that did
    /// not start. The kind (and the component of an `unavailable` one, and the keys of its detail)
    /// is what the other end sent as fields, never read from its words ([`AppError::reported`]).
    #[error("{message}")]
    Reported {
        /// The words, as the other end said them.
        message: String,
        /// Which of external design §18's kinds, one of this release's words.
        kind: &'static str,
        /// The error's `detail` as the other end sent it, the component of an `unavailable` one
        /// included.
        detail: serde_json::Map<String, serde_json::Value>,
    },
    /// A command finished only in part: the message names what did not
    /// happen and the report (the command's own JSON shape) says what did.
    #[error("{message}")]
    Partial {
        /// What did not happen.
        message: String,
        /// The command's report, printed as the JSON value.
        report: serde_json::Value,
        /// Which of external design §18's kinds it is (RFC 018): no default.
        fault: Fault,
    },
    /// `task output` could not show what was asked (handoff 004d): an action that is not the
    /// task's (`not_found`), one that never ran or an external tool's stream (`state`), a
    /// whole copy that was not kept or was removed (`not_found`), an action reference that is
    /// too short or matches several (`invalid_request`).
    #[error("{detail}")]
    Output {
        /// What was wrong.
        detail: String,
        /// The error kind of external design §18.
        kind: &'static str,
    },
    /// A command that writes was refused because another process holds the store, and the
    /// message names the holder (LIM-O3; `mimlys model probe`).
    #[error("{detail}")]
    StoreInUse {
        /// Who holds it, and what to do.
        detail: String,
        /// The holder's process id, when it recorded itself.
        pid: Option<u32>,
    },
    /// A second stop signal ended the command while its request was in flight (external design
    /// §18, §19.2; RFC 019 decision 3): the command does not know whether the request took
    /// effect, and `request` is the id the events it wrote carry. Made by the command alone, never
    /// by the runtime or a daemon, and only to be written: the process then exits 1.
    #[error("{message}")]
    Interrupted {
        /// The leaving line's words.
        message: String,
        /// The id of the request that was in flight; never its content.
        request: String,
    },
    /// A task reference matched nothing or more than one task.
    #[error("{detail}")]
    TaskRef {
        /// What was wrong.
        detail: String,
        /// Whether nothing matched (else: ambiguous).
        not_found: bool,
    },
}

/// The component an `unavailable` error names (external design §18): these five words are the
/// whole set (handoff 004d; `daemon` from handoff 018a-4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Component {
    /// The model backend: an engine that does not answer.
    ModelBackend,
    /// The tools' provider.
    ToolProvider,
    /// The permissions of a directory (Windows).
    Permissions,
    /// An interpreter download.
    Download,
    /// A daemon that a client cannot use: it does not answer, the connection is lost and not made
    /// again, it refuses the request, or it runs another version, configuration or secret.
    Daemon,
}

impl Component {
    /// The word `detail.component` carries.
    pub fn word(self) -> &'static str {
        match self {
            Component::ModelBackend => "model_backend",
            Component::ToolProvider => "tool_provider",
            Component::Permissions => "permissions",
            Component::Download => "download",
            Component::Daemon => "daemon",
        }
    }
}

/// Which kind of external design §18 a local failure is (RFC 018). A construction of
/// [`AppError::Io`] or [`AppError::Partial`] must choose one: `internal` is a defect of mimlys
/// and of nothing the person can fix, so it is never what an omission becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A setting or an argument the person must give or fix: `invalid_request`.
    InvalidRequest,
    /// A backend, engine or download that does not answer: `unavailable`, with its component.
    Unavailable(Component),
    /// A real fault of mimlys or of this machine's own files (a failed write, a store that cannot
    /// be read): `internal`.
    Internal,
    /// A stop signal ended the command before its work was done, and no request was left in
    /// flight: `interrupted`, with no `detail.request` (`task prune`; external design §18).
    Interrupted,
}

impl Fault {
    /// The kind's word.
    pub fn kind(self) -> &'static str {
        match self {
            Fault::InvalidRequest => "invalid_request",
            Fault::Unavailable(_) => "unavailable",
            Fault::Internal => "internal",
            Fault::Interrupted => mimlys_core::runtime::KIND_INTERRUPTED,
        }
    }

    /// The `detail.component` of an `unavailable` error, and of no other.
    pub fn component(self) -> Option<String> {
        match self {
            Fault::Unavailable(component) => Some(component.word().to_owned()),
            Fault::InvalidRequest | Fault::Internal | Fault::Interrupted => None,
        }
    }
}

impl AppError {
    /// The error kind of external design §18.
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::Config(_) => "invalid_request",
            AppError::Runtime(e) => e.kind(),
            AppError::Permissions(_)
            | AppError::Download(_)
            | AppError::Workspace(mimlys_core::spi::WorkspaceError::PermissionsNotApplied {
                ..
            }) => "unavailable",
            AppError::Persistence(PersistenceError::NewerRecord { .. }) => "state",
            // A store a newer release wrote reads with that release or a later one: the person
            // can fix it, so it is not a defect of mimlys (REQ-CLI-010, CLR-13).
            AppError::Persistence(PersistenceError::NewerSchema { .. }) => "unavailable",
            AppError::Io { fault, .. } | AppError::Partial { fault, .. } => fault.kind(),
            AppError::Persistence(_) => "internal",
            AppError::Workspace(
                mimlys_core::spi::WorkspaceError::Conflict { .. }
                | mimlys_core::spi::WorkspaceError::Unlisted { .. }
                | mimlys_core::spi::WorkspaceError::EditedSince { .. },
            ) => "conflict",
            AppError::Workspace(mimlys_core::spi::WorkspaceError::NotFound { .. }) => "not_found",
            AppError::Workspace(
                mimlys_core::spi::WorkspaceError::Refused { .. }
                | mimlys_core::spi::WorkspaceError::Unreadable { .. }
                | mimlys_core::spi::WorkspaceError::ReadFailed { .. },
            ) => "state",
            AppError::Workspace(_) => "internal",
            AppError::Output { kind, .. } => kind,
            AppError::UntrustedPlace { .. } | AppError::UntrustedPeer { .. } => "denied",
            AppError::Reported { kind, .. } => kind,
            AppError::StoreInUse { .. } => "conflict",
            AppError::Interrupted { .. } => mimlys_core::runtime::KIND_INTERRUPTED,
            AppError::TaskRef {
                not_found: true, ..
            } => "not_found",
            AppError::TaskRef { .. } => "invalid_request",
        }
    }

    /// The component an `unavailable` error names, in its `detail.component` (external design §18;
    /// handoff 004d): `Some` for every error of the kind `unavailable` and for no other. The words
    /// are the ones the runtime already uses where it names a component (`model_backend`,
    /// `tool_provider`), and `permissions` and `download` for the two refusals the command line
    /// makes itself. The matches have no wildcard: a new error, or a new kind of a runtime
    /// error, does not compile until it says whether it is `unavailable` and which component.
    pub fn component(&self) -> Option<String> {
        match self {
            AppError::Runtime(e) => e.component(),
            AppError::Workspace(e) => workspace_component(e),
            AppError::Permissions(_) => Some("permissions".into()),
            AppError::Download(_) => Some("download".into()),
            AppError::Io { fault, .. } | AppError::Partial { fault, .. } => fault.component(),
            AppError::Reported { kind, detail, .. } if *kind == "unavailable" => detail
                .get("component")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned),
            AppError::Reported { .. } => None,
            AppError::Config(_)
            | AppError::Persistence(_)
            | AppError::Output { .. }
            | AppError::UntrustedPlace { .. }
            | AppError::UntrustedPeer { .. }
            | AppError::StoreInUse { .. }
            | AppError::Interrupted { .. }
            | AppError::TaskRef { .. } => None,
        }
    }

    /// The JSON error object.
    ///
    /// A command whose document is a report of its own ([`AppError::Partial`]) gets the error
    /// object **beside** its report, `error: {kind, message, detail}`, so that a script reads the
    /// kind of every exit 1 in one place (external design §18; handoff 018a-4). No field of the
    /// report changes. A report that carries an error object already (`status` of a configuration
    /// that does not load builds its own, with the setting's name) keeps it.
    pub fn to_json(&self) -> serde_json::Value {
        let error = self.error_object();
        if let AppError::Partial { report, .. } = self {
            let mut document = report.clone();
            if let Some(object) = document.as_object_mut() {
                object.entry("error").or_insert(error);
            }
            return document;
        }
        serde_json::json!({ "error": error })
    }

    /// The error object: `{kind, message, detail}`.
    fn error_object(&self) -> serde_json::Value {
        let mut detail = match self {
            AppError::Config(e) => serde_json::json!({ "parameter": e.key }),
            AppError::Download(e) => serde_json::json!({
                "url": e.url,
                "last_status": e.last_status,
            }),
            AppError::Workspace(e) => match e.paths() {
                Some(paths) => serde_json::json!({ "paths": paths }),
                None => serde_json::json!({}),
            },
            // What the runtime says of its own error: also what a failure that was recorded
            // answers a repeat with (external design §4).
            AppError::Runtime(e) => e.detail().unwrap_or_else(|| serde_json::json!({})),
            AppError::StoreInUse { pid, .. } => serde_json::json!({ "holder_pid": pid }),
            AppError::Interrupted { request, .. } => serde_json::json!({ "request": request }),
            AppError::UntrustedPlace { path, .. } => serde_json::json!({
                "reason": UNTRUSTED_PLACE,
                "path": path.to_string_lossy(),
            }),
            AppError::UntrustedPeer { .. } => serde_json::json!({ "reason": UNTRUSTED_PEER }),
            AppError::Reported { detail, .. } => serde_json::Value::Object(detail.clone()),
            _ => serde_json::json!({}),
        };
        // Every `unavailable` names the component that was not reachable.
        if let Some(component) = self.component() {
            detail["component"] = serde_json::json!(component);
        }
        serde_json::json!({ "kind": self.kind(), "message": self.to_string(), "detail": detail })
    }

    /// A place that mimlys refuses on purpose, from the typed refusal that says so (never from a
    /// text): `denied`, `detail.reason: "untrusted_place"`, `detail.path`.
    pub fn untrusted(place: &mimlys_exec::confine::UntrustedPlace) -> Self {
        AppError::UntrustedPlace {
            detail: place.detail.clone(),
            path: place.path.clone(),
        }
    }

    /// A daemon that this client cannot use: `unavailable`, `component: "daemon"`, and a message
    /// that names `mimlys daemon restart` or `mimlys daemon status` (handoff 018a-4).
    pub fn daemon_unusable<S: AsRef<str>>(detail: S) -> Self {
        AppError::Io {
            detail: crate::messages::daemon_unusable(detail.as_ref()),
            fault: Fault::Unavailable(Component::Daemon),
        }
    }

    /// What an error says of itself beside its words, to send across the daemon's connection
    /// (handoff 018a-5): its kind, the component of an `unavailable` one, and the other keys of
    /// its `detail` (`reason`, `path`, `parameter`, `holder_pid`), when it has any.
    pub fn said(&self) -> Said {
        let mut keys = match self.error_object()["detail"].clone() {
            serde_json::Value::Object(keys) => keys,
            _ => serde_json::Map::new(),
        };
        let component = keys
            .remove("component")
            .and_then(|c| c.as_str().map(str::to_owned));
        Said {
            kind: Some(self.kind().to_owned()),
            component,
            keys: (!keys.is_empty()).then_some(keys),
        }
    }

    /// The error that another process said with its kind: `said` (what [`AppError::said`] made of
    /// it, as it crossed) and its words `message`. **The kind is the field, never read from the
    /// words.** Where the other end said no kind, or one that this release does not know (a newer
    /// release's), the error is `internal`, as every error from the other end was before the kind
    /// crossed; an `unavailable` that names no component names `daemon`, the component that failed
    /// to say it.
    pub fn reported(said: Said, message: String) -> Self {
        let Some(kind) = said
            .kind
            .as_deref()
            .and_then(mimlys_core::runtime::known_error_kind)
        else {
            return AppError::Io {
                detail: message,
                fault: Fault::Internal,
            };
        };
        let mut detail = said.keys.unwrap_or_default();
        if kind == "unavailable" {
            detail.insert(
                "component".to_owned(),
                serde_json::json!(
                    said.component
                        .unwrap_or_else(|| Component::Daemon.word().to_owned())
                ),
            );
        }
        AppError::Reported {
            message,
            kind,
            detail,
        }
    }
}

/// An error's kind and what goes with it, as it crosses between a daemon and its client (handoff
/// 018a-5): the fields of an answer that carries an error as words, and of a process's error
/// document. Every field is optional: an end that says none is read as `internal` by
/// [`AppError::reported`].
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Said {
    /// The kind's word (external design §18).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The component of an `unavailable` error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    /// The other keys of the error's `detail`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<serde_json::Map<String, serde_json::Value>>,
}

/// `detail.reason` of a place that mimlys refuses on purpose (external design §18).
pub const UNTRUSTED_PLACE: &str = "untrusted_place";

/// `detail.reason` of a process of another account at the daemon's address (external design §18;
/// handoff 018a-5).
pub const UNTRUSTED_PEER: &str = "untrusted_peer";

/// The component of a workspace error of the kind `unavailable`: the permissions of a directory
/// that could not be written (Windows).
fn workspace_component(e: &mimlys_core::spi::WorkspaceError) -> Option<String> {
    e.component().map(str::to_owned)
}

/// The running process.
pub struct App {
    /// The configuration and where it came from.
    pub loaded: Loaded,
    /// The data directory.
    pub data_dir: PathBuf,
    /// The runtime of this process, when this process is the store's owner (embedded mode; the
    /// daemon's own app). A command that changes anything sends its requests through
    /// [`App::client`], never to a method of this; it is `None` in a client of a daemon, which
    /// holds no store ([`App::runtime`]).
    pub(crate) runtime: Option<Arc<Runtime>>,
    /// What a command reads directly, in either mode (REQ-PERS-013): the store read-only (the
    /// owner's own store in embedded mode, a reader's in a client of a daemon) and the reading
    /// half of the workspaces.
    pub reader: Reader,
    /// `--detach`: a command that follows a task returns when it runs, and leaves it to the
    /// daemon.
    pub detach: bool,
    /// The policy in force: what the configuration resolves to, as the runtime was given it.
    pub policy: mimlys_core::policy::Policy,
    /// This process as a session.
    pub session: Session,
    /// The one client of the control API, over this process's own runtime: every command sends
    /// its requests through it (external design §4; handoff 014b).
    pub client: Client,
    /// The backend named `default` (REQ-CFG-007): the one a task runs on unless its level's
    /// envelope names another (RFC 015, REQ-TASK-013), and the one the runtime's status shows.
    pub backend: Backend,
    /// The configured backends by name, where the runtime finds the backend a task names, at
    /// every start. A backend is made when it is first asked for: a command that runs no task
    /// makes none of them but `default`.
    pub backends: Arc<ConfiguredBackends>,
    /// What each backend probe found, once it ran, by the backend's name (LIM-M4).
    /// Lock: recovered. One insert.
    backend_probe: std::sync::Mutex<std::collections::BTreeMap<String, BackendProbe>>,
    /// The store, as the runtime holds it: the fitness probe builds a runtime of its own over it
    /// (REQ-MDL-011).
    pub(crate) store: Option<Arc<dyn Persistence>>,
    /// What the confinement probe found at the start, which the probe's runtime is given too.
    pub(crate) confinement: mimlys_core::confine::Probe,
    /// The registry of the user's runtimes, where the engine gates are (RFC 013 decision 7).
    pub(crate) registry_dir: Result<PathBuf, String>,
    /// This process as an owner of an entry of the registry.
    pub(crate) owner: crate::registry::Owner,
    /// What recovery did at startup.
    pub recovered: Vec<Recovered>,
    /// The tasks recovery left as they are, because a record of theirs holds a word that a newer
    /// release wrote (REQ-MAIN-006).
    pub left_as_is: Vec<LeftAsIs>,
    /// The promotions found `applying` at startup, restored from their backups and recorded
    /// `failed` (external design 16.3).
    pub recovered_promotions: Vec<RecoveredPromotion>,
    /// The worker handle (started at the first `run_*` execution).
    pub worker: Arc<mimlys_exec::worker::Worker>,
    /// The interpreters in force.
    pub interpreters: Vec<mimlys_exec::interpreters::Configured>,
    /// The configured MCP servers (RFC 009).
    pub servers: Arc<mimlys_mcp::tools::Servers>,
    /// The declared host tools (RFC 011 §6).
    pub host_tools: Vec<mimlys_core::host_tool::HostToolDeclaration>,
    /// The dependency step's worker, when a tool declares `network` (RFC 011 §8).
    pub fetch_worker: Option<Arc<mimlys_exec::worker::Worker>>,
    /// The AppContainer and its permission record (Windows; RFC 011 §3, §7).
    /// Lock: ending. A request changes it in several steps (apply, revoke); a half-changed container is the confinement's read set.
    pub container: std::sync::Mutex<Option<crate::toolchain::Container>>,
    /// Declared host tools this machine cannot run yet, with the reason
    /// (`acl_not_applied: <path>` until `toolchain grant` is run).
    pub host_tools_unavailable: std::collections::BTreeMap<String, String>,
    /// The declared host tools a task's tools are built from, which a daemon refreshes when it
    /// serves a `toolchain grant` or `revoke` ([`App::refresh_host_tools`]).
    pub usable_host_tools: crate::workspace::HostToolList,
    /// macOS, an Xcode selected: `xcrun`'s cache file when the runtime could
    /// not make it before starting the worker (external design §13.3); `status`
    /// says so with the remedy. `None` everywhere else and when it is there.
    pub xcrun_cache_missing: Option<PathBuf>,
}

/// Makes `xcrun`'s cache (macOS, an Xcode selected, the cache absent) by
/// running `xcrun --find <tool>` for each tool of the warming's list here,
/// outside any sandbox, waiting at most LIM-O8 for each (RFC 011 Amendment 2,
/// implementation decisions, point 8). Returns
/// the cache file if it is still missing afterwards; the run goes on all the
/// same (the tool's own error then names the cause). Nothing elsewhere.
pub fn warm_xcrun_cache() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        match mimlys_exec::confine::macos::ensure_xcrun_cache() {
            mimlys_exec::confine::macos::xcrun::CacheState::Missing { file } => Some(file),
            _ => None,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// The read and write sets of the worker (RFC 011 §1, §6): the workspaces
/// and the temporary directory writable; mimlys's own `interpreters`
/// directory, the worker binary and each configured interpreter module **as
/// files** (RFC 017: not their directories, which may hold anything else the
/// user installed beside them), the declared toolchain paths and the system's
/// read-only.
pub fn confinement_spec(
    data_dir: &Path,
    interpreters: &[mimlys_exec::interpreters::Configured],
    host_tools: &[mimlys_core::host_tool::HostToolDeclaration],
    deny_network: bool,
) -> mimlys_exec::confine::ConfinementSpec {
    let mut read_paths: Vec<PathBuf> = vec![data_dir.join("interpreters"), data_dir.join("tmp")];
    read_paths.extend(interpreters.iter().map(|i| i.module.clone()));
    read_paths.push(worker_binary());
    read_paths.extend(system_read_paths());
    if !deny_network {
        read_paths.extend(network_read_paths());
    }
    for d in host_tools {
        read_paths.extend(d.read_paths.iter().map(PathBuf::from));
    }
    read_paths.sort();
    read_paths.dedup();
    let mut write_paths = vec![data_dir.join("workspaces"), data_dir.join("tmp")];
    if cfg!(unix) {
        write_paths.push(PathBuf::from("/dev/null"));
    }
    mimlys_exec::confine::ConfinementSpec {
        read_paths,
        write_paths,
        deny_network,
        memory_bytes: mimlys_core::limits::LIM_H2_HOST_MEMORY_BYTES,
        max_processes: mimlys_core::limits::LIM_H3_HOST_PROCESSES,
        // LIM-H7; the policy's `[policy.ceiling] cpu_share` replaces it where the policy is known.
        cpu_share: mimlys_core::limits::LIM_H7_CPU_SHARE_PERCENT,
        data_dir: data_dir.to_path_buf(),
        marker: None,
    }
}

/// The system's directories the worker and its tools read (RFC 011 §1,
/// external design §13.3). On Windows they are readable by every application
/// package already, so the set names only what mimlys adds (none). macOS has
/// a list of its own, the measured minimum of RFC 011 Amendment 2 (settled),
/// point 8; not `/opt`, which is Homebrew's. Linux has none of `/etc` or `/opt`
/// either (handoff 011j): what a tool needs of `/etc` was measured, and the
/// only entries it asked for are the dependency step's ([`network_read_paths`]);
/// a toolchain under `/opt` is declared in its tool's `read_paths`.
fn system_read_paths() -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        mimlys_exec::confine::macos::system_read_paths()
    } else if cfg!(unix) {
        [
            "/usr",
            "/lib",
            "/lib64",
            "/bin",
            "/sbin",
            "/dev/urandom",
            "/dev/random",
            "/dev/zero",
        ]
        .iter()
        .map(PathBuf::from)
        .collect()
    } else {
        Vec::new()
    }
}

/// What the dependency step's worker (the one with the network) reads of `/etc`
/// on Linux, and no other worker: the resolver's configuration and the
/// system's certificate bundle, each only where it exists.
///
/// **Measured** (handoff 011j, with `cargo fetch`, `curl` and `getent` on
/// Ubuntu x86_64 and aarch64 and on Arch): `/etc/resolv.conf`, without which a
/// name does not resolve, and `/etc/ssl/certs/ca-certificates.crt`, without
/// which the TLS handshake has no trust anchors. `nsswitch.conf`, `hosts`,
/// `passwd` and `group` were tried and no failure asked for them. A link is
/// followed, so a bundle that is a link into `/etc/ca-certificates` is
/// admitted as the file it points to.
///
/// **Not measured** (handoff 011l): `/etc/pki/tls/certs/ca-bundle.crt` (the
/// Fedora and RHEL families) and `/etc/ssl/ca-bundle.pem` (openSUSE), the
/// bundles of those families' documented layout, added so that the step that
/// worked there in 0.9.0 keeps working. They are public data and are admitted
/// to this worker alone. No failure on such a machine has been seen.
pub fn network_read_paths() -> Vec<PathBuf> {
    network_read_paths_where(|p| p.exists())
}

/// [`network_read_paths`] with the test of existence passed in.
pub fn network_read_paths_where(exists: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    if cfg!(target_os = "linux") {
        NETWORK_READ_CANDIDATES
            .iter()
            .map(PathBuf::from)
            .filter(|p| exists(p))
            .collect()
    } else {
        Vec::new()
    }
}

/// The files the dependency step's worker may read of `/etc`, in the order of
/// [`network_read_paths`]: the first two measured, the last two not.
pub const NETWORK_READ_CANDIDATES: [&str; 4] = [
    "/etc/resolv.conf",
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/ca-bundle.pem",
];

/// The read paths that hold whatever the declarations say: the data
/// directory's `interpreters` and `tmp`, the worker binary (the file, not its
/// directory: RFC 017) and the system's. A `command` must lie under these or
/// under its tool's declared `read_paths` (external design §13.5): a tool
/// beside mimlys, such as `~/.cargo/bin/cargo`, declares its directory. On Windows the system's directories
/// are named here too, as the container reads them already.
pub fn fixed_read_paths(data_dir: &Path) -> Vec<PathBuf> {
    let mut paths = vec![data_dir.join("interpreters"), data_dir.join("tmp")];
    paths.push(worker_binary());
    paths.extend(system_read_paths());
    if cfg!(windows) {
        for var in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(dir) = std::env::var_os(var).filter(|v| !v.is_empty()) {
                paths.push(PathBuf::from(dir));
            }
        }
    }
    paths
}

/// The environment variable that names the worker binary: a test seam, read **only with
/// `debug_assertions` on** (as `MIMLYS_RUN_DIR` is; [`worker_binary_seam`]). It is not part of the
/// contract (external design §22).
pub const WORKER_BIN_ENV: &str = "MIMLYS_WORKER_BIN";

/// What the seam's value counts for: itself (if not empty) in a debug build, nothing in a release.
fn worker_binary_seam(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        value.filter(|v| !v.is_empty()).map(PathBuf::from)
    } else {
        None
    }
}

/// The worker binary: `mimlys-worker` beside this executable. A build with `debug_assertions` on
/// (a test's) takes `MIMLYS_WORKER_BIN` in its place ([`WORKER_BIN_ENV`]); a release never does.
pub fn worker_binary() -> PathBuf {
    if let Some(p) = worker_binary_seam(std::env::var_os(WORKER_BIN_ENV)) {
        return p;
    }
    let name = if cfg!(windows) {
        "mimlys-worker.exe"
    } else {
        "mimlys-worker"
    };
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

/// The error of a failed `create_private_dir`. A refused permission lock
/// (another runtime is writing the directory's permissions past LIM-O7, or
/// the lock cannot be taken) is recognized by its type, never by its text:
/// the start fails `unavailable` and the next applies them (external design
/// §13.5, §18). So is a directory that mimlys refuses on purpose (owned by
/// another account, Windows): `denied`, `untrusted_place` (handoff 018a-4).
/// Any other failure carries its text.
pub(crate) fn data_dir_error(data_dir: &Path, e: std::io::Error) -> AppError {
    if let Some(place) = mimlys_exec::confine::UntrustedPlace::of(&e) {
        return AppError::untrusted(place);
    }
    match e
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<mimlys_exec::confine::dacl_wait::Refusal>())
    {
        Some(refusal) => AppError::Permissions(refusal.clone()),
        None => AppError::Io {
            detail: format!(
                "cannot create the data directory {}: {e}; make it writable for you, or set `data_dir` under [runtime] in the configuration to a directory that is",
                data_dir.display()
            ),
            fault: Fault::Internal,
        },
    }
}

/// The refusal of a command that writes while another process holds the store, naming the holder
/// (LIM-O3): its process and since when, read without the lock as `status` reads it. Every writer
/// is refused through this function (`App::open`), `model probe` included.
pub fn store_in_use(data_dir: &Path) -> AppError {
    let holder = mimlys_persist::open_read_only(data_dir)
        .ok()
        .and_then(|store| match store.probe_lock() {
            mimlys_persist::LockState::Held(holder) => holder,
            _ => None,
        });
    // The holder may be a daemon (REQ-PERS-014): said as that, so that the user knows what to
    // stop. Found in the registry, where the daemon records itself.
    let daemon = holder.as_ref().and_then(|h| {
        let dir = crate::registry::default_dir().ok()?;
        let registry = crate::registry::Registry::new(
            dir,
            crate::registry::Bounds::default(),
            Arc::new(SystemClock),
        );
        registry
            .daemon_of(&data_dir.to_string_lossy())
            .ok()
            .flatten()
            .filter(|d| d.pid == h.pid)
    });
    AppError::StoreInUse {
        detail: match (&daemon, &holder) {
            (Some(_), Some(h)) => crate::messages::store_in_use_by_daemon(h.pid, &h.since),
            _ => crate::messages::store_in_use(holder.as_ref().map(|h| (h.pid, h.since.as_str()))),
        },
        pid: holder.map(|h| h.pid),
    }
}

/// Who opens the app, and so whose recovery runs at its start (handoff 018b-12, item 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// A command of its own (embedded mode).
    Command,
    /// The daemon (external design §19.5).
    Daemon,
}

impl Host {
    /// The recovery options the start's recovery runs under. **`recovery.auto_resume` is a
    /// daemon's** (external design §16.3, §19): only a daemon, at its start, drives the task the
    /// recovery sets running ([`mimlys_core::driver::Driver::drive_recovered`]); a command's
    /// recovery has no driver to give it a step, and a task it set `running` would hold the
    /// place with nothing to run it. A command's recovery halts the task `recovered`, as with
    /// `auto_resume = false`, and the user resumes it as any recovered task.
    fn recovery(self, configured: mimlys_core::policy::Recovery) -> mimlys_core::policy::Recovery {
        match self {
            Host::Daemon => configured,
            Host::Command => mimlys_core::policy::Recovery { auto_resume: false },
        }
    }
}

impl App {
    /// Removes the socket a daemon that died left for this data directory (external design
    /// §19.5). **For an embedded command's app, which holds the store's lock**, and for no other:
    /// an app served by a daemon holds no lock, and the daemon removes the stale socket itself as
    /// it binds its own.
    pub fn remove_stale_socket(&self) {
        if let Ok(run_dir) = &self.registry_dir {
            crate::daemon::connect::remove_stale_socket(run_dir, &self.data_dir);
        }
    }

    /// Opens the data directory, recovers, checks consistency and builds
    /// the runtime (REQ-PERS-006, REQ-PERS-007).
    pub fn open(loaded: Loaded) -> Result<Self, AppError> {
        Self::open_with(loaded, None)
    }

    /// As [`App::open`], with a backend supplied by the caller (the test harness).
    pub fn open_with(
        loaded: Loaded,
        backend: Option<Arc<dyn ModelBackend>>,
    ) -> Result<Self, AppError> {
        Self::open_in(loaded, backend, None)
    }

    /// As [`App::open_with`], the registry of the user's runtimes being the directory `registry`
    /// instead of the platform's (the tests of two runtimes of one user in one process).
    pub fn open_in(
        loaded: Loaded,
        backend: Option<Arc<dyn ModelBackend>>,
        registry: Option<PathBuf>,
    ) -> Result<Self, AppError> {
        Self::open_by(
            loaded,
            backend,
            registry,
            Host::Command,
            mimlys_persist::sqlite::open,
        )
    }

    /// As [`App::open_in`], the store of the data directory opened by `open_store`: the daemon
    /// does not wait for a store that another daemon holds (`daemon::server::open_the_store`).
    /// `host` says whose recovery runs ([`Host`]).
    pub fn open_by(
        loaded: Loaded,
        backend: Option<Arc<dyn ModelBackend>>,
        registry: Option<PathBuf>,
        host: Host,
        open_store: impl FnOnce(&Path) -> Result<Store, PersistenceError>,
    ) -> Result<Self, AppError> {
        let confinement = mimlys_exec::confine::platform();
        let config = loaded.config.clone();
        let data_dir = config.data_dir()?;
        // REQ-WS-001: owner-only from the start (Unix mode 0700; Windows a
        // protected DACL for the current user), before anything is placed
        // in it and before the container's entries go on the subdirectories.
        mimlys_exec::confine::create_private_dir(&data_dir)
            .map_err(|e| data_dir_error(&data_dir, e))?;
        let policy = config.resolve_policy()?;
        let recovery = host.recovery(policy.recovery);
        // Every writer opens the store here; while another process holds it, each is refused with
        // the holder named (LIM-O3), by the one function (`store_in_use`).
        let store = open_store(&data_dir).map_err(|e| match e {
            PersistenceError::Locked => store_in_use(&data_dir),
            other => AppError::from(other),
        })?;
        let ids = SystemIds;
        let now = mimlys_core::clock::Clock::now(&SystemClock);

        let patterns: Vec<String> = policy
            .exclusions
            .materialize
            .iter()
            .chain(policy.exclusions.secrets.iter())
            .cloned()
            .collect();
        let interpreters = config.interpreters(&data_dir)?;
        let languages: Vec<String> = interpreters.iter().map(|i| i.language.clone()).collect();
        let host_tools = config.host_tools();
        // The write set is the workspaces and `<data>/tmp`, on every platform.
        for dir in ["workspaces", "tmp", "interpreters"] {
            // Handoff 011o, D5: on Windows the container's entries and the tools'
            // writes land on these directories, so none of them is a link (a
            // junction would carry them to another place); at every start.
            if cfg!(windows) {
                mimlys_exec::confine::task_paths::refuse_link(&data_dir.join(dir)).map_err(
                    |e| match mimlys_exec::confine::UntrustedPlace::of(&e) {
                        Some(place) => AppError::untrusted(place),
                        None => AppError::Io {
                            detail: e.to_string(),
                            fault: Fault::Internal,
                        },
                    },
                )?;
            }
            mimlys_exec::confine::create_private_subdir(&data_dir.join(dir)).map_err(|e| {
                AppError::Io {
                    detail: format!(
                        "cannot create {}: {}",
                        data_dir.join(dir).display(),
                        e.kind()
                    ),
                    fault: Fault::Internal,
                }
            })?;
        }
        // Windows (RFC 011 §3, §7): the AppContainer exists and mimlys's own
        // directories carry its entries; a declared path without its entry
        // leaves that tool unavailable until `toolchain grant`.
        // The worker binary and each module are entries on the files, not on their
        // directories (RFC 017): the entry is not inherited, so nothing beside them is
        // reached and the write propagates to nothing.
        let mut runtime_read: Vec<PathBuf> = vec![data_dir.join("interpreters")];
        runtime_read.extend(interpreters.iter().map(|i| i.module.clone()));
        runtime_read.push(worker_binary());
        let container = crate::toolchain::prepare(
            &data_dir,
            &crate::toolchain::RuntimePaths {
                workspaces: &data_dir.join("workspaces"),
                tmp: &data_dir.join("tmp"),
                read: runtime_read,
            },
        )?;
        let host_tools_unavailable: std::collections::BTreeMap<String, String> = host_tools
            .iter()
            .filter_map(|d| {
                crate::toolchain::unavailable_reason(container.as_ref(), d)
                    .map(|reason| (d.name.clone(), reason))
            })
            .collect();
        let usable_host_tools = crate::workspace::HostToolList::new(
            host_tools
                .iter()
                .filter(|d| !host_tools_unavailable.contains_key(&d.name))
                .cloned()
                .collect(),
        );
        // REQ-CONF-009: what a previous runtime left behind dies first.
        let record = data_dir.join("worker.json");
        let orphans = mimlys_exec::worker::reap_orphans(&record);
        let spec = mimlys_exec::confine::ConfinementSpec {
            cpu_share: policy.ceiling.cpu_share,
            ..confinement_spec(&data_dir, &interpreters, &host_tools, true)
        };
        let limits = mimlys_exec::sandbox::Limits {
            fuel: config.sandbox.fuel,
            deadline_ms: config.sandbox.deadline_ms.max(1) as u64,
            memory_bytes: config.sandbox.memory_mib as usize * 1024 * 1024,
            output_bytes: config.sandbox.output_bytes as usize,
        };
        let worker = mimlys_exec::worker::Worker::new(mimlys_exec::worker::WorkerConfig {
            program: worker_binary(),
            interpreters: interpreters.clone(),
            confinement,
            limits,
            spec: Some(spec),
            host_tools: host_tools.clone(),
            record: Some(record),
        });
        // RFC 011 §8: the dependency step's worker keeps every clause but N.
        // Its record is kept like the task worker's, so that the next start finds and ends what
        // a runtime that was killed left (REQ-CONF-009; RFC 022 decision 14).
        let fetch_record = data_dir.join("worker-dependency-step.json");
        let fetch_orphans = mimlys_exec::worker::reap_orphans(&fetch_record);
        let orphans = orphans + fetch_orphans;
        let fetch_worker = host_tools.iter().any(|d| d.network).then(|| {
            mimlys_exec::worker::Worker::new(mimlys_exec::worker::WorkerConfig {
                program: worker_binary(),
                interpreters: vec![],
                confinement: mimlys_exec::confine::platform(),
                limits,
                spec: Some(mimlys_exec::confine::ConfinementSpec {
                    cpu_share: policy.ceiling.cpu_share,
                    ..confinement_spec(&data_dir, &interpreters, &host_tools, false)
                }),
                host_tools: host_tools.clone(),
                record: Some(fetch_record),
            })
        });
        // Before the first worker starts (the probe is one; the dependency
        // step's starts later): `xcrun`'s cache, which a sandboxed tool cannot make.
        let xcrun_cache_missing = warm_xcrun_cache();
        // RFC 011 §1: the probe is a real worker's report of its own confinement.
        let probe = worker.probe_confined();
        let tier = probe.tier_with(&policy.accept_best_effort);
        let host_tools_available = tier.tier == mimlys_core::event::Tier::Full;
        // REQ-SEC-003: where host tools are offered, the worker that serves
        // them (the dependency step's too) is checked at every spawn against its
        // own report of its confinement, not against this probe's, which is another process.
        if host_tools_available {
            worker.require_mandatory_clauses(&policy.accept_best_effort);
            if let Some(fetch) = &fetch_worker {
                fetch.require_mandatory_clauses(&policy.accept_best_effort);
            }
        }
        let servers = Arc::new(mimlys_mcp::tools::Servers::new(
            config
                .servers(&data_dir, &loaded.secrets)
                .into_iter()
                .map(|config| {
                    // On Windows a daemon marks each server's process as its own tree.
                    #[cfg(windows)]
                    let config = {
                        let mut config = config;
                        config.on_spawn = Some(mimlys_mcp::server::SpawnHook(Arc::new(
                            crate::daemon::marks::mark,
                        )));
                        config
                    };
                    mimlys_mcp::server::Server::new(config)
                })
                .collect(),
        ));
        let policy_for_app = policy.clone();
        let workspaces = Arc::new(
            LocalWorkspaces::new(
                data_dir.clone(),
                patterns,
                config.workspace.max_bytes,
                config.workspace.max_files,
            )?
            .with_sandbox(crate::workspace::SandboxTools {
                worker: Arc::clone(&worker),
                languages,
                deadline_ms: config.sandbox.deadline_ms,
                host_tools: usable_host_tools.clone(),
                host_tools_available,
                fetch_worker: fetch_worker.clone(),
            })
            .with_external(Arc::clone(&servers)),
        );
        let reader_workspaces = Arc::clone(&workspaces);
        // A fitness probe that a crash cut short is not the user's: its task, its workspace and
        // its scope go before recovery, which would otherwise report the task as recovered
        // (REQ-MDL-011, THR-40).
        let probe_left =
            crate::probe::leftovers::remove(&store, &*workspaces, &data_dir, &SystemClock);
        if probe_left.found() {
            tracing::info!(
                "removed what a fitness probe left when it ended in the middle of its work: {} task(s), {} unfinished workspace copy(ies), {} scope(s)",
                probe_left.tasks,
                probe_left.copies,
                probe_left.scopes.len()
            );
        }
        if !probe_left.left.is_empty() {
            tracing::warn!(
                "{} path(s) of a fitness probe could not be removed and will be tried at the next start: {}",
                probe_left.left.len(),
                probe_left.left.join(", ")
            );
        }
        let pass = recover_all_reporting(
            &store,
            &RecoveryContext {
                ids: &ids,
                now,
                policy_hash: policy.hash(),
                recovery,
            },
            &*workspaces,
        )?;
        let recovered = pass.recovered;
        // A task that recovery set running again and that began under another configuration
        // follows the one in force now, and the start says so (REQ-CAP-010).
        for r in recovered.iter().filter(|r| r.state == "running") {
            if let Ok(Some(task)) = mimlys_core::spi::PersistenceRead::load_task(&store, r.task_id)
                && let Some(line) =
                    crate::commands::task::another_configuration(&task, &policy.hash())
            {
                tracing::warn!("{line}");
            }
        }
        // A task that holds a word of a newer release was left exactly as it is, and the start
        // said so, once per task (REQ-MAIN-006): the release that wrote the word acts on it.
        for left in &pass.left {
            tracing::warn!(
                "{}",
                crate::messages::left_by_recovery(
                    &left.task_id.to_string(),
                    &left.record,
                    &left.word
                )
            );
        }
        let left_as_is = pass.left;
        // A promotion found `applying` did not finish: restored from its backup, recorded
        // `failed` (external design 14.5, 16.3). Its project is not a task's workspace, so the
        // order against the recovery of tasks does not matter.
        let recovered_promotions = recover_promotions(
            &store,
            &RecoveryContext {
                ids: &ids,
                now,
                policy_hash: policy.hash(),
                recovery,
            },
            &*workspaces,
        )?;
        for r in &recovered_promotions {
            tracing::warn!("{}", crate::messages::promotion_recovered(r));
        }
        // The files of a task deletion that committed and did not finish (handoff 006b).
        let deletions = recover_deletions(
            &store,
            &mimlys_persist::snapshots::SnapshotFiles::open(&data_dir)?,
            &*workspaces,
        )?;
        if !deletions.failed.is_empty() {
            tracing::warn!(
                "{} path(s) of a deleted task could not be removed and will be tried at the next start: {}",
                deletions.failed.len(),
                deletions.failed.join(", ")
            );
        }
        // The last recovery step (external design 16.3, REQ-WS-012): the
        // snapshot journals a crash left, before the integrity check reads
        // the snapshots. Nothing is printed; the event records what was done.
        let recovery_ctx = RecoveryContext {
            ids: &ids,
            now,
            policy_hash: policy.hash(),
            recovery,
        };
        recover_snapshot_journals(
            &store,
            &mimlys_persist::snapshots::SnapshotFiles::open(&data_dir)?,
            &recovery_ctx,
        )?;
        // The blob files a crash left without a row (REQ-PERS-005): this start is the store's
        // only writer (the lock) and has stored no blob yet, so no file is waiting for its row.
        let blob_files = recover_blob_files(&store)?;
        if !blob_files.removed.is_empty() {
            tracing::info!(
                "removed {} blob file(s) that no record named, left by a process that ended in the middle of a write",
                blob_files.removed.len()
            );
        }
        if !blob_files.failed.is_empty() {
            tracing::warn!(
                "{} blob file(s) that no record names could not be removed and will be tried at the next start: {}",
                blob_files.failed.len(),
                blob_files.failed.join(", ")
            );
        }
        mimlys_persist::integrity::check(&store, now)?;
        let backend = Backend::make_default(&loaded, backend)?;
        let store: Arc<dyn Persistence> = Arc::new(store);
        // RFC 013 decision 5: the executions of the user's runtimes share LIM-X5 slots, counted
        // in a registry of the user's own. A registry that cannot be found is an admission that
        // says so and lets the execution go on, like one that cannot be used.
        let registry_dir = registry
            .map(Ok)
            .unwrap_or_else(crate::registry::default_dir);
        let owner = crate::registry::Owner {
            pid: std::process::id(),
            data_dir: data_dir.to_string_lossy().into_owned(),
        };
        let admission = crate::registry::slots_in(
            registry_dir.clone(),
            config.runtime.admission_slots,
            owner.clone(),
        );
        // RFC 013 decision 7: the model requests of the user's runtimes to one endpoint share
        // `max_in_flight` places, in the same registry. The fake backend has no endpoint.
        let gate = backend.gate(registry_dir.clone(), owner.clone());
        // The configured backends by name, for a task whose envelope names another than `default`
        // (RFC 015, Amendment 1, item 4). `default` is the one made above; none other is made
        // before a task asks for it.
        let backends = Arc::new(ConfiguredBackends::new(
            loaded.clone(),
            registry_dir.clone(),
            owner.clone(),
            config
                .backends
                .contains_key(crate::backends::DEFAULT)
                .then(|| Arc::new(backend.clone())),
        ));
        let confinement = probe.clone();
        let shared_store = Arc::clone(&store);
        let reader = Reader::new(
            Arc::clone(&store) as Arc<dyn mimlys_core::spi::PersistenceRead>,
            Arc::clone(&reader_workspaces) as Arc<dyn mimlys_core::spi::WorkspaceRead>,
            Arc::new(SystemClock),
        );
        let policy_in_force = policy_for_app;
        let runtime = Runtime::new(RuntimeDeps {
            persistence: store,
            backend: Arc::clone(&backend.adapter),
            backend_name: backend.name.clone(),
            workspaces,
            policy,
            ids: Arc::new(ids),
            clock: Arc::new(SystemClock),
            runtime_version: env!("CARGO_PKG_VERSION").to_owned(),
            rules: PlatformRules::current(),
            probe: probe.clone(),
            secrets: loaded.secrets.clone(),
            context_chars: backend.section.context_chars,
            output_bytes: config.sandbox.output_bytes as usize,
        })?
        .with_admission(admission)
        .with_backends(backends.clone())
        .with_effort_levels(config.effort_levels());
        let runtime = match gate {
            Some(gate) => runtime.with_engine_gate(gate),
            None => runtime,
        };
        runtime.record_started()?;
        if orphans > 0 {
            runtime.record_server_events(&[mimlys_core::event::Event::RuntimeOrphansKilled {
                count: orphans,
            }])?;
        }
        let runtime = Arc::new(runtime);
        let session = Session {
            id: format!("pid:{}", std::process::id()),
            os_user: os_user(),
        };
        Ok(Self {
            loaded,
            data_dir,
            client: Client::in_process(Arc::clone(&runtime), session.clone()),
            runtime: Some(runtime),
            reader,
            detach: false,
            policy: policy_in_force,
            session,
            backend,
            backends,
            backend_probe: std::sync::Mutex::new(std::collections::BTreeMap::new()),
            store: Some(shared_store),
            confinement,
            registry_dir,
            owner,
            recovered,
            left_as_is,
            recovered_promotions,
            worker,
            interpreters,
            servers,
            host_tools,
            fetch_worker,
            container: std::sync::Mutex::new(container),
            host_tools_unavailable,
            usable_host_tools,
            xcrun_cache_missing,
        })
    }

    /// A `host_tool` grant for a tool this machine cannot run yet is refused
    /// with the reason, rather than issued to change nothing (RFC 011 §7).
    pub fn check_host_tool_grant(
        &self,
        kind: &mimlys_core::grant::GrantKind,
    ) -> Result<(), AppError> {
        if let mimlys_core::grant::GrantKind::HostTool { name } = kind
            && let Some(reason) = self.host_tools_unavailable.get(name)
        {
            return Err(AppError::Io {
                detail: crate::messages::host_tool_unavailable_grant(name, reason),
                fault: Fault::InvalidRequest,
            });
        }
        Ok(())
    }

    /// Reads again which declared host tools this machine can run, from the directories' own
    /// permissions, and offers exactly those to the tasks whose tools are built from now on. A
    /// daemon calls it after a `toolchain grant` or `revoke` it serves (handoff 014d-5): its
    /// list was read when it started, and a grant made through it is for the next task's tool.
    /// A task already running keeps the tools it was given.
    pub fn refresh_host_tools(&self) {
        let usable: Vec<_> = {
            let guard = self.container.ending();
            self.host_tools
                .iter()
                .filter(|d| crate::toolchain::unavailable_reason(guard.as_ref(), d).is_none())
                .cloned()
                .collect()
        };
        self.usable_host_tools.set(usable);
    }

    /// Whether a path of the read set carries the container's entry on
    /// Windows (`Some`), or needs none (`None`).
    pub fn path_applied(&self, path: &str) -> Option<bool> {
        let guard = self.container.ending();
        guard
            .as_ref()
            .and_then(|c| crate::toolchain::applied(c, Path::new(path)))
    }

    /// The read set the worker runs under (REQ-CONF-008), for `toolchain list` and `status`.
    pub fn read_set(&self) -> Vec<String> {
        confinement_spec(&self.data_dir, &self.interpreters, &self.host_tools, true)
            .read_paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    /// Probes the backend named `name` once (LIM-M4; RFC 008 §4): the model listing and the
    /// structured-output mode. A `schema` backend whose server refuses the schema is an error
    /// naming the fix. Returns the notice to print when `auto` fell back to plain text. The
    /// backend is the one the task about to start runs on, found by its name: no other is
    /// contacted.
    pub async fn probe_backend_named(&self, name: &str) -> Result<Option<String>, AppError> {
        if self.backend_probe.recovered().contains_key(name) {
            return Ok(None);
        }
        let backend = self.backends.get(name)?;
        let (probe, notice) = backend.probe().await?;
        // Ollama chooses its context when it loads the model: where the probe could not
        // read it, it is read once more after the first reply (REQ-MDL-003).
        if let (Some(adapter), Some(needed)) = (&backend.openai, probe.context_needed_tokens)
            && probe.context_engine == Some(mimlys_model::openai::context::Engine::Ollama)
            && probe.context_tokens.is_none()
        {
            adapter.warn_if_loaded_context_is_small(needed, move |tokens| {
                crate::output::diag(crate::messages::context_too_small_warning(
                    Some(mimlys_model::openai::context::Engine::Ollama),
                    tokens,
                    needed,
                    None,
                ));
            });
        }
        self.backend_probe
            .recovered()
            .insert(name.to_owned(), probe);
        Ok(notice)
    }

    /// What the profile `profile` does with a rejection that does not say (`on_reject`; REQ-APR-007),
    /// for the approval card to say which its `[r]eject` does. The policy is the one this process
    /// holds, which a daemon's client holds the same as the daemon (a request from a client whose
    /// configuration differs is refused, REQ-SEC-016); `None` for a profile the policy does not
    /// have: the card then makes no claim, because the runtime refuses a rejection of that task
    /// (external design §10.1).
    pub fn on_reject_of(&self, profile: &str) -> Option<mimlys_core::policy::OnReject> {
        self.policy.profile(profile).map(|p| p.on_reject)
    }

    /// The warning for the probe's finding of the backend `name`, when the engine's context is
    /// below the need (REQ-MDL-003): one line, for standard error. The run goes on.
    pub fn context_warning_for(&self, name: &str) -> Option<String> {
        self.backend_probe_of(name)?.context_warning()
    }

    /// Whether the configured backend can produce decisions at all: the fake backend without a
    /// script cannot, and a command that runs steps says so before creating or continuing
    /// anything (REQ-CFG-002 lets such a process run `status`, `check` and the task commands
    /// that need no decision).
    pub fn backend_ready(&self) -> Result<(), AppError> {
        // A configuration without a backend named `default` has none to run a task on, and no
        // command picks another (RFC 015, Amendment 1): it says so, and lists the configured ones.
        self.loaded.config.default_backend()?;
        self.backend.ready()
    }

    /// As [`App::backend_ready`] for the backend `name`, which a task's level names.
    pub fn backend_ready_for(&self, name: &str) -> Result<(), AppError> {
        self.backends.get(name)?.ready()
    }

    /// The probe result of the backend `name`, when the probe ran.
    pub fn backend_probe_of(&self, name: &str) -> Option<BackendProbe> {
        self.backend_probe.recovered().get(name).cloned()
    }

    /// Ends the worker (REQ-CONF-009) and records `runtime.stopped`.
    pub fn close(&self) -> Result<(), AppError> {
        self.worker.shutdown();
        if !self.servers.is_empty() {
            let servers = Arc::clone(&self.servers);
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(servers.shutdown())
            });
            // Their stop events belong to the audit (RFC 009 §1).
            if let Some(runtime) = &self.runtime {
                runtime.record_server_events(&self.servers.drain_events())?;
            }
        }
        // A client of a daemon owns nothing that records a stop.
        if let Some(runtime) = &self.runtime {
            runtime.record_stopped()?;
        }
        Ok(())
    }

    /// Gives the store up while this app still lives (external design §19.5, the daemon's end):
    /// its lock is free from here, and nothing more is read or written through it. A client of a
    /// daemon holds none.
    pub fn release_store(&self) -> Result<(), AppError> {
        if let Some(store) = &self.store {
            store.release()?;
        }
        Ok(())
    }

    /// The runtime of this process: its owner's (embedded mode, the daemon). A client of a
    /// daemon has none: what it needs of the store it reads (`reader`) or asks of the daemon
    /// (`client`), and a command that needs the runtime itself is not one a daemon serves.
    pub fn runtime(&self) -> Result<&Arc<Runtime>, AppError> {
        self.runtime.as_ref().ok_or_else(|| AppError::Io {
            detail: crate::messages::NEEDS_THE_STORE_ITSELF.to_owned(),
            fault: Fault::Internal,
        })
    }

    /// The servers' status (RFC 009 §8). Each server is started, within LIM-O6, and listed, so
    /// that the status shows the tools as a task would import them: a server that is not running
    /// is started by it. That start is made for no task, and is never counted against any task's
    /// restarts (LIM-X3).
    pub fn server_status(&self) -> Vec<mimlys_mcp::ServerStatus> {
        if self.servers.is_empty() {
            return Vec::new();
        }
        let servers = Arc::clone(&self.servers);
        tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(servers.status()))
    }

    /// Resolves a task id or a unique prefix of one.
    pub fn resolve_task(&self, text: &str) -> Result<TaskId, AppError> {
        resolve_task_ref(text, || {
            Ok(self
                .reader
                .list_tasks()?
                .into_iter()
                .map(|t| t.task_id)
                .collect())
        })
    }

    /// The configuration in force.
    pub fn config(&self) -> &Config {
        &self.loaded.config
    }

    /// The id source (for records the commands build).
    pub fn ids(&self) -> &dyn IdSource {
        &SystemIds
    }
}

/// Resolves a task id or a unique prefix of one (at least four characters)
/// among the tasks `tasks` lists; the list is read only when a prefix needs it.
pub(crate) fn resolve_task_ref(
    text: &str,
    tasks: impl FnOnce() -> Result<Vec<TaskId>, AppError>,
) -> Result<TaskId, AppError> {
    if let Ok(uuid) = uuid::Uuid::parse_str(text) {
        return Ok(TaskId::from_uuid(uuid));
    }
    let text = text.trim();
    if text.len() < 4 {
        return Err(AppError::TaskRef {
            detail: "give a task id or at least four characters of it".into(),
            not_found: false,
        });
    }
    let matches: Vec<TaskId> = tasks()?
        .into_iter()
        .filter(|id| id.to_string().starts_with(text))
        .collect();
    match matches.as_slice() {
        [one] => Ok(*one),
        [] => Err(AppError::TaskRef {
            detail: format!("no task starts with {text}"),
            not_found: true,
        }),
        many => Err(AppError::TaskRef {
            detail: format!(
                "{} tasks start with {text}; give more characters",
                many.len()
            ),
            not_found: false,
        }),
    }
}

/// The operating-system user, for audit records (REQ-APR-009).
pub fn os_user() -> String {
    ["USER", "USERNAME", "LOGNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "unknown".into())
}

#[cfg(test)]
mod tests;
