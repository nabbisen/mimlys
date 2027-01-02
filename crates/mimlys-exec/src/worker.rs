//! The runtime's side of the worker (external design §13.1; REQ-ARCH-008,
//! REQ-TOOL-007, REQ-CONF-009): spawn through the confinement interface,
//! probe once, send one execution at a time, cancel within LIM-O2, treat
//! the worker's death as an execution failure and restart it lazily at most
//! LIM-X3 times per task.

use crate::confine::{ConfinedChild, Confinement, WorkerCommand};
use crate::interpreters::Configured;
use crate::protocol::{
    FrameError, Replay, Request, Response, frame_limit, read_frame, write_frame,
};
use mimlys_core::action::{
    EffectView, ExecutionMetrics, FailureCause, HostFaultDetail, Termination,
};
use mimlys_core::confine::{Clause, ClauseState, Probe};
use mimlys_core::guard::Guarded;
use mimlys_core::ids::{ActionId, ExecutionId, TaskId};
use mimlys_core::limits::{LIM_O2_CANCEL_MS, LIM_X3_RESTARTS, LIM_X4_WORKER_START_MS};
use mimlys_core::spi::{Cancellation, ExecutionOutcome};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How to start the worker.
pub struct WorkerConfig {
    /// The worker binary.
    pub program: PathBuf,
    /// Interpreters to load and verify at start.
    pub interpreters: Vec<Configured>,
    /// The confinement to spawn through.
    pub confinement: Box<dyn Confinement>,
    /// The guards' values (`[sandbox]`; the deadline is per execution).
    pub limits: crate::sandbox::Limits,
    /// What the worker confines itself with (RFC 011 §1); `None` only in tests of the sandbox alone.
    pub spec: Option<crate::confine::ConfinementSpec>,
    /// The declared host tools the worker may run (RFC 011 §6).
    pub host_tools: Vec<mimlys_core::host_tool::HostToolDeclaration>,
    /// Where the live worker's record is kept for orphan reaping (REQ-CONF-009).
    pub record: Option<PathBuf>,
}

/// The record of a live worker, for a later runtime to reap it (REQ-CONF-009).
#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct WorkerRecord {
    /// The process id.
    pub pid: u32,
    /// Its start time (`/proc/<pid>/stat` field 22), to tell a reused pid apart.
    #[serde(default)]
    pub start_time: Option<u64>,
    /// The delegated cgroup, when one holds the tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cgroup: Option<PathBuf>,
    /// macOS (handoff 011p): the marker of the worker's profile, with which
    /// a later runtime finds the worker's members from outside the sandbox.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marker: Option<String>,
}

/// Terminates what a previous runtime left behind, from its record; returns how many trees were killed.
pub fn reap_orphans(record: &std::path::Path) -> u32 {
    let Ok(text) = std::fs::read_to_string(record) else {
        return 0;
    };
    // macOS keeps the record until the sweep of its members is done, so that a
    // runtime that dies in the middle of it leaves the record for the next.
    #[cfg(not(target_os = "macos"))]
    let _ = std::fs::remove_file(record);
    let Ok(r) = serde_json::from_str::<WorkerRecord>(&text) else {
        #[cfg(target_os = "macos")]
        let _ = std::fs::remove_file(record);
        return 0;
    };
    #[cfg(target_os = "linux")]
    {
        let mut killed = 0;
        if let Some(c) = &r.cgroup
            && crate::confine::linux::kill_cgroup(c)
        {
            killed += 1;
            // The kill is asynchronous; the directory goes once it is empty.
            let deadline = std::time::Instant::now() + Duration::from_millis(LIM_O2_CANCEL_MS);
            while !crate::confine::linux::remove_cgroup(c) && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        if start_time_of(r.pid) == r.start_time
            && r.start_time.is_some()
            && let Some(pid) = rustix::process::Pid::from_raw(r.pid as i32)
        {
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
            crate::confine::linux::kill_descendants(r.pid, Duration::from_millis(LIM_O2_CANCEL_MS));
            let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
            if killed == 0 {
                killed += 1;
            }
        }
        killed
    }
    // macOS (handoff 011p, item 3): what the worker left in its sandbox, found
    // from outside by the marker the record holds.
    #[cfg(target_os = "macos")]
    {
        let killed = sweep_recorded(&r);
        let _ = std::fs::remove_file(record);
        killed
    }
    // Windows: the job's kill-on-close ends the tree when the runtime's
    // handle closes, crash included; nothing can be left to reap.
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = r;
        0
    }
}

/// macOS: sweeps the members of the worker a crashed runtime recorded, from
/// outside the sandbox, within LIM-O2. The half of the verification that needs
/// no member comes first (no worker is alive at the next start): the call is
/// there and the runtime is not itself taken for a member. A record without a
/// marker (0.10's) has nothing to find. Returns 1 when a member was signalled.
#[cfg(target_os = "macos")]
fn sweep_recorded(r: &WorkerRecord) -> u32 {
    use crate::confine::macos::outside;
    let Some(marker) = &r.marker else {
        return 0;
    };
    if let Err(why) = outside::verify_outsider(marker) {
        tracing::warn!(
            target: "mimlys_worker",
            "a worker a previous runtime left is not swept: the sweep outside the sandbox is unavailable: {why}"
        );
        return 0;
    }
    match outside::sweep(marker, Duration::from_millis(LIM_O2_CANCEL_MS)) {
        Ok(report) => {
            if !report.sweep.complete {
                tracing::warn!(
                    target: "mimlys_worker",
                    "tree_kill_incomplete: members of a worker a previous runtime left remained after the sweep from outside"
                );
            }
            u32::from(report.sweep.killed > 0)
        }
        Err(why) => {
            tracing::warn!(
                target: "mimlys_worker",
                "tree_kill_incomplete: the sweep from outside the sandbox could not run: {why}"
            );
            0
        }
    }
}

/// `/proc/<pid>/stat` field 22, when the process exists.
#[cfg(target_os = "linux")]
fn start_time_of(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = stat.rsplit_once(')')?.1;
    after.split_whitespace().nth(19)?.parse().ok()
}

/// Whether the runtime can sweep a worker's members from outside the sandbox
/// (macOS; handoff 011p, item 4), as the last verification found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OutsideSweep {
    /// No worker has been verified (none was started, or this platform has no such sweep).
    #[default]
    NotChecked,
    /// The test told the worker's own process from the runtime: the sweep runs.
    Verified,
    /// It did not; the reason. Nothing is signalled from outside, and the
    /// worker's own sweeper alone runs, as in 0.10.
    Unavailable(String),
}

/// What the worker reported at start.
#[derive(Clone, Debug, Default)]
pub struct WorkerFacts {
    /// Engine version.
    pub engine_version: String,
    /// Loaded interpreters: language → hash.
    pub interpreters: BTreeMap<String, String>,
    /// Interpreters that failed to load: language → reason.
    pub interpreter_errors: BTreeMap<String, String>,
}

/// One execution request.
#[derive(Clone, Debug)]
pub struct Execution {
    /// Owning task (for LIM-X3 accounting).
    pub task_id: TaskId,
    /// Ids.
    pub execution_id: ExecutionId,
    /// Action.
    pub action_id: ActionId,
    /// Tool name.
    pub tool: String,
    /// Canonical arguments.
    pub arguments: serde_json::Value,
    /// Effect.
    pub effect: EffectView,
    /// Deadline.
    pub deadline_ms: i64,
    /// Workspace root.
    pub workspace_root: String,
    /// Read-only workspace.
    pub read_only: bool,
    /// Replay.
    pub replay: Option<Replay>,
}

struct Live {
    child: ConfinedChild,
    stdin: Box<dyn std::io::Write + Send>,
    frames: Receiver<Result<Response, FrameError>>,
    /// The largest frame either side accepts, from the bounds in force ([`frame_limit`]).
    frame_limit: usize,
    facts: WorkerFacts,
    /// The worker's own cgroup, recorded for a later runtime and removed at its end.
    cgroup: Option<PathBuf>,
    /// The task this worker was made for, where workers are made per task ([`Worker::per_task`]).
    task: Option<TaskId>,
    /// The marker of its profile (macOS), recorded with it.
    marker: Option<String>,
}

/// The worker handle. One execution at a time (LIM-X2).
pub struct Worker {
    config: WorkerConfig,
    /// Lock: recovered. The lock is held across a whole execution; a panic of the host there leaves a child that may be mid-frame, and the data is then not used as it is: the handle's own handling of a worker that died (take it, kill its tree, spawn another) is what the next use meets.
    live: Mutex<Option<Live>>,
    /// Lock: recovered. A cache of the probe: read, and replaced whole (`Some(probe.clone())`); a cache that was not made is made again.
    probe_cache: Mutex<Option<Probe>>,
    /// When set, what the administrator accepted as best effort: every worker
    /// this handle spawns must report the mandatory clauses before it is used.
    /// Lock: recovered. One assignment of the whole list of clauses, and read; the list is there whole or it is not.
    require: Mutex<Option<Vec<Clause>>>,
    /// Workers are made per task (see `Worker::per_task`).
    per_task: std::sync::atomic::AtomicBool,
    /// Each worker's specification carries a marker of its own (see
    /// [`Worker::with_marker`]): on macOS, where the profile names it.
    markers: std::sync::atomic::AtomicBool,
    /// What the last verification of the sweep from outside the sandbox found.
    /// Lock: recovered. One assignment of an enum.
    outside: Mutex<OutsideSweep>,
    /// A test makes the known member's answer wrong (the verification fails).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    verify_wrong: std::sync::atomic::AtomicBool,
    /// Lock: recovered. One increment of one task's count, one removal, one read: a count short by one is one restart more that LIM-X3 allows, and it is never half an increment.
    restarts: Mutex<BTreeMap<TaskId, u32>>,
    /// Lock: recovered. One assignment of the whole value (`live.facts.clone()`), and a clone of it.
    facts: Mutex<WorkerFacts>,
    /// The execution in flight, for the span of the log thread's lines.
    reader_span: mimlys_core::log_span::ReaderSpan,
    /// The process of the worker that was started last and has not ended, 0 when none: what the
    /// daemon asks, from another thread, without waiting for the lock of an execution
    /// (REQ-SEC-016: the worker leads a session, which is the daemon's own tree).
    pid: std::sync::atomic::AtomicU32,
    /// The Job Object of that worker (Windows), 0 when none: the daemon's own tree there is a
    /// process in it.
    #[cfg(windows)]
    job: std::sync::atomic::AtomicUsize,
}

impl Worker {
    /// The process of the worker, when one runs. It leads a session of its own (the confinement's
    /// spawn), and its host tools' groups are in that session.
    pub fn process_id(&self) -> Option<u32> {
        match self.pid.load(std::sync::atomic::Ordering::SeqCst) {
            0 => None,
            pid => Some(pid),
        }
    }

    /// The Job Object of the worker, when one runs (Windows): its tree is the daemon's own.
    #[cfg(windows)]
    pub fn tree_job(&self) -> Option<crate::daemon_pipe::JobRef> {
        match self.job.load(std::sync::atomic::Ordering::SeqCst) {
            0 => None,
            raw => Some(crate::daemon_pipe::JobRef::from_raw(raw)),
        }
    }

    /// A handle; the process starts at the first execution (or `start`).
    pub fn new(config: WorkerConfig) -> Arc<Self> {
        Arc::new(Self {
            config,
            live: Mutex::new(None),
            probe_cache: Mutex::new(None),
            require: Mutex::new(None),
            per_task: std::sync::atomic::AtomicBool::new(
                cfg!(any(target_os = "macos", windows))
                    || (cfg!(debug_assertions)
                        && std::env::var_os("MIMLYS_PROBE_WORKER_PER_TASK").is_some()),
            ),
            markers: std::sync::atomic::AtomicBool::new(cfg!(target_os = "macos")),
            outside: Mutex::new(OutsideSweep::NotChecked),
            // Debug builds only: the tests of the command line make the verification fail.
            verify_wrong: std::sync::atomic::AtomicBool::new(
                cfg!(debug_assertions)
                    && std::env::var_os("MIMLYS_TEST_OUTSIDE_VERIFY_WRONG").is_some(),
            ),
            restarts: Mutex::new(BTreeMap::new()),
            facts: Mutex::new(WorkerFacts::default()),
            reader_span: mimlys_core::log_span::ReaderSpan::new(),
            pid: std::sync::atomic::AtomicU32::new(0),
            #[cfg(windows)]
            job: std::sync::atomic::AtomicUsize::new(0),
        })
    }

    /// The probe (REQ-CONF-003, RFC 011 §1): a real worker started with the
    /// specification and `--probe` reports what its self-confinement held;
    /// the result is cached for the process. Without a specification, or when
    /// the worker cannot be started, every clause is unavailable with the reason.
    pub fn probe_confined(&self) -> Probe {
        if let Some(p) = self.probe_cache.recovered().as_ref() {
            return p.clone();
        }
        let probe = self
            .run_probe()
            .unwrap_or_else(|reason| Probe::unavailable(&reason));
        *self.probe_cache.recovered() = Some(probe.clone());
        probe
    }

    /// What to say when the worker's program is not a file (RFC 021 Amendment 2): that it is
    /// missing, where it was looked for and what to do, in place of the operating system's
    /// error, which says neither. `None` when it is there, and for a program named without a
    /// directory (found on the search path, which is not looked at here). At most LIM-I5
    /// characters: a long path is cut at its start.
    fn missing_program(&self) -> Option<String> {
        let program = &self.config.program;
        if program.is_file() || program.parent().is_none_or(|d| d.as_os_str().is_empty()) {
            return None;
        }
        let name = program.file_name()?.to_string_lossy().into_owned();
        let tail = ": put it beside `mimlys` (Install)";
        let head = format!("`{name}` is not at `");
        let room = mimlys_core::limits::LIM_I5_MESSAGE_CHARS
            .saturating_sub(head.chars().count() + "`".len() + tail.chars().count());
        let path = program.to_string_lossy();
        let shown = if path.chars().count() > room {
            let kept: String = path.chars().rev().take(room.saturating_sub(1)).collect();
            format!("…{}", kept.chars().rev().collect::<String>())
        } else {
            path.into_owned()
        };
        Some(format!("{head}{shown}`{tail}"))
    }

    fn run_probe(&self) -> Result<Probe, String> {
        if let Some(missing) = self.missing_program() {
            return Err(missing);
        }
        let spec = self.with_marker(self.config.spec.clone())?;
        let spec = spec
            .as_ref()
            .ok_or_else(|| "no confinement specification".to_owned())?;
        let mut args = vec![
            "--probe".to_owned(),
            "--confine".to_owned(),
            serde_json::to_string(spec).expect("serializes"),
        ];
        // macOS (handoff 011p, item 4): the probe worker is held after it has
        // answered, so that the test that finds a worker's members from outside
        // the sandbox is verified on a worker that is alive, and `status` can say
        // when it does not hold.
        let hold = cfg!(target_os = "macos") && spec.marker.is_some();
        if hold {
            args.push("--hold".to_owned());
        }
        for d in &self.config.host_tools {
            args.push("--host-tool".into());
            args.push(serde_json::to_string(d).expect("serializes"));
        }
        let command = WorkerCommand {
            program: self.config.program.clone(),
            args,
            env: worker_env(),
            current_dir: None,
        };
        let mut child = self
            .config
            .confinement
            .spawn(&command, Some(spec))
            .map_err(|e| e.to_string())?;
        let mut held_stdin = child.take_stdin();
        if !hold {
            drop(held_stdin.take());
        }
        // Both streams are drained by threads: a worker that neither writes
        // nor exits must end in the timed wait, never in a blocking read.
        let (first_rx, out_rx) = if hold {
            let (first, rest) = drain_first_line(child.take_stdout());
            (Some(first), rest)
        } else {
            (None, drain(child.take_stdout()))
        };
        let err_rx = drain(child.take_stderr());
        let mut first_line = String::new();
        if let Some(first_rx) = first_rx {
            if let Ok(line) = first_rx.recv_timeout(Duration::from_millis(LIM_X4_WORKER_START_MS)) {
                first_line = line;
                if let Some(marker) = &spec.marker {
                    let _ = self.verify_member(child.id() as i32, marker);
                }
            }
            // The probe worker may end now.
            drop(held_stdin.take());
        }
        if !child.wait_within(Duration::from_millis(LIM_X4_WORKER_START_MS)) {
            let activity = child
                .activity()
                .map(|a| format!("; {a}"))
                .unwrap_or_default();
            child.kill_tree();
            let err = err_rx
                .recv_timeout(Duration::from_millis(LIM_O2_CANCEL_MS))
                .unwrap_or_default();
            return Err(format!(
                "worker probe timed out after {LIM_X4_WORKER_START_MS} ms{activity}{}",
                stderr_note(&err)
            ));
        }
        let status = child.try_wait().ok().flatten();
        let out = first_line
            + &out_rx
                .recv_timeout(Duration::from_millis(LIM_O2_CANCEL_MS))
                .unwrap_or_default();
        let err = err_rx
            .recv_timeout(Duration::from_millis(LIM_O2_CANCEL_MS))
            .unwrap_or_default();
        let value: serde_json::Value = serde_json::from_str(out.trim()).map_err(|_| {
            format!(
                "worker probe unreadable (exit {}){}",
                status.map_or("unknown".to_owned(), |s| s.to_string()),
                stderr_note(&err)
            )
        })?;
        // The probe process has exited; its own cgroup is empty and goes now.
        #[cfg(target_os = "linux")]
        if let Some(dir) = value["cgroup"].as_str() {
            let _ = crate::confine::linux::remove_cgroup(std::path::Path::new(dir));
        }
        let letters: BTreeMap<String, ClauseState> =
            serde_json::from_value(value["clauses"].clone())
                .map_err(|_| "worker probe unreadable".to_owned())?;
        let mut clauses = BTreeMap::new();
        for c in Clause::ALL {
            let state = letters
                .get(&c.letter().to_string())
                .cloned()
                .unwrap_or_else(|| ClauseState::unavailable("not reported"));
            clauses.insert(c, state);
        }
        // The CPU part of clause C, beside the clauses and never one of them.
        let cpu = Some(
            letters
                .get(mimlys_core::confine::CPU_PART_KEY)
                .cloned()
                .unwrap_or_else(|| ClauseState::unavailable("not reported")),
        );
        Ok(Probe { clauses, cpu })
    }

    /// From now on every worker this handle spawns must report, in its own
    /// answer to the first request, every mandatory clause enforced (or best
    /// effort and in `accepted`, as for the tier) before any work is sent to
    /// it; a short report fails the spawn with the reason (REQ-SEC-003,
    /// REQ-CONF-003). The probe that decides the tier is another process: it
    /// says what the machine can do, not what this worker did. Called when the
    /// runtime offers host tools; the dependency step's worker is exempt from
    /// clause N, which it does not have by design (REQ-CONF-007).
    pub fn require_mandatory_clauses(&self, accepted: &[Clause]) {
        *self.require.recovered() = Some(accepted.to_vec());
    }

    /// The clauses this handle's workers are not asked for.
    fn exempt_clauses(&self) -> Vec<Clause> {
        match &self.config.spec {
            Some(spec) if !spec.deny_network => vec![Clause::Network],
            _ => vec![],
        }
    }

    /// The probe: the spawn side's clauses, merged with what a running worker
    /// reports about itself (REQ-CONF-003).
    pub fn probe(&self) -> Probe {
        self.config.confinement.probe()
    }

    /// What the last started worker reported.
    pub fn facts(&self) -> WorkerFacts {
        self.facts.recovered().clone()
    }

    /// Starts the worker now and probes it.
    pub fn start(&self) -> Result<WorkerFacts, String> {
        let mut live = self.live.recovered();
        if live.is_none() {
            *live = Some(self.spawn(None)?);
        }
        Ok(live.as_ref().map(|l| l.facts.clone()).unwrap_or_default())
    }

    fn spawn(&self, task: Option<&Execution>) -> Result<Live, String> {
        if let Some(missing) = self.missing_program() {
            return Err(missing);
        }
        // The specification the worker confines itself with: narrowed to the task of
        // the execution that makes it, where workers are made per task.
        let spec = match task {
            Some(execution) => self.spec_for(execution)?,
            None => self.config.spec.clone(),
        };
        let spec = self.with_marker(spec)?;
        let mut args = vec![
            "--serve".to_owned(),
            "--fuel".to_owned(),
            self.config.limits.fuel.to_string(),
            "--memory-bytes".to_owned(),
            self.config.limits.memory_bytes.to_string(),
            "--output-bytes".to_owned(),
            self.config.limits.output_bytes.to_string(),
        ];
        for i in &self.config.interpreters {
            args.push("--interpreter".into());
            args.push(format!(
                "{}={}:{}:{}",
                i.language,
                i.module.to_string_lossy(),
                i.sha256,
                i.script_name
            ));
        }
        if let Some(spec) = &spec {
            args.push("--confine".into());
            args.push(serde_json::to_string(spec).expect("serializes"));
        }
        // What the administrator accepted as best effort: the worker applies
        // the same rule to its own report before it runs a host tool.
        if let Some(accepted) = self.require.recovered().as_ref()
            && !accepted.is_empty()
        {
            args.push("--accept-best-effort".into());
            args.push(accepted.iter().map(|c| c.letter()).collect());
        }
        if tracing::enabled!(target: "mimlys_worker", tracing::Level::DEBUG) {
            args.push("--trace".into());
        }
        for d in &self.config.host_tools {
            args.push("--host-tool".into());
            args.push(serde_json::to_string(d).expect("serializes"));
        }
        let command = WorkerCommand {
            program: self.config.program.clone(),
            args,
            env: worker_env(),
            current_dir: None,
        };
        let mut child = self
            .config
            .confinement
            .spawn(&command, spec.as_ref())
            .map_err(|e| e.to_string())?;
        let stdin = child.take_stdin().ok_or("worker stdin")?;
        let stdout = child.take_stdout().ok_or("worker stdout")?;
        let stderr = child.take_stderr().ok_or("worker stderr")?;
        let (tx, frames) = channel();
        let limit = frame_limit(self.config.limits.output_bytes);
        std::thread::Builder::new()
            .name("mimlys-worker-frames".into())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    let frame = read_frame::<Response>(&mut reader, limit);
                    let eof = matches!(frame, Err(FrameError::Eof));
                    if tx.send(frame).is_err() || eof {
                        return;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        // This thread outlives the step that started the worker, which serves
        // many: each line is written in the span of the execution in flight
        // when it is read (none between executions), not in a span captured here.
        let reader_span = self.reader_span.clone();
        std::thread::Builder::new()
            .name("mimlys-worker-log".into())
            .spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    reader_span
                        .current()
                        .in_scope(|| match crate::trace::classify(&line) {
                            crate::trace::LineKind::Trace(t) => {
                                tracing::debug!(target: "mimlys_worker", "worker trace: {t}")
                            }
                            crate::trace::LineKind::Warn(t) => {
                                tracing::warn!(target: "mimlys_worker", "{t}")
                            }
                            crate::trace::LineKind::Other(line) => {
                                tracing::info!(target: "mimlys_worker", "{line}")
                            }
                        });
                }
            })
            .map_err(|e| e.to_string())?;
        let mut live = Live {
            child,
            stdin,
            frames,
            frame_limit: limit,
            facts: WorkerFacts::default(),
            cgroup: None,
            task: task.map(|e| e.task_id),
            marker: spec.as_ref().and_then(|s| s.marker.clone()),
        };
        self.pid
            .store(live.child.id(), std::sync::atomic::Ordering::SeqCst);
        #[cfg(windows)]
        self.job.store(
            live.child.tree_job().map_or(0, |j| j.raw()),
            std::sync::atomic::Ordering::SeqCst,
        );
        tracing::debug!(target: "mimlys_worker", "worker {} started, probing", live.child.id());
        let probing = Instant::now();
        write_frame(&mut live.stdin, &Request::Probe, limit).map_err(|e| e.to_string())?;
        match live
            .frames
            .recv_timeout(Duration::from_millis(LIM_X4_WORKER_START_MS))
        {
            Ok(Ok(Response::ProbeResult {
                engine_version,
                interpreters,
                interpreter_errors,
                cgroup,
                clauses,
            })) => {
                tracing::debug!(
                    target: "mimlys_worker",
                    "worker probe answered in {} ms",
                    probing.elapsed().as_millis()
                );
                // The worker's own report, before any work is sent to it
                // (REQ-SEC-003): the process that serves is the one that confined itself.
                let short = self
                    .require
                    .recovered()
                    .as_ref()
                    .map(|accepted| report_shortfall(&clauses, accepted, &self.exempt_clauses()))
                    .unwrap_or_default();
                if !short.is_empty() {
                    live.child.kill_tree();
                    #[cfg(target_os = "linux")]
                    if let Some(dir) = &cgroup {
                        let _ = crate::confine::linux::remove_cgroup(std::path::Path::new(dir));
                    }
                    return Err(format!(
                        "the worker's own report of its confinement is short: {}",
                        short.join("; ")
                    ));
                }
                live.cgroup = cgroup;
                live.facts = WorkerFacts {
                    engine_version,
                    interpreters,
                    interpreter_errors,
                };
                *self.facts.recovered() = live.facts.clone();
                self.verify_outside(&mut live);
                self.write_record(&live);
                Ok(live)
            }
            other => {
                let activity = live
                    .child
                    .activity()
                    .map(|a| format!("; {a}"))
                    .unwrap_or_default();
                live.child.kill_tree();
                // A worker of another build is named as that (handoff 004d-4): the runtime
                // and the worker must speak the same protocol version, and are one install.
                if let Ok(Err(FrameError::Version(theirs))) = &other {
                    return Err(format!(
                        "the worker speaks protocol version {theirs}, this runtime {}; the worker and the runtime must be of the same build",
                        crate::protocol::PROTOCOL_VERSION
                    ));
                }
                Err(format!("worker probe failed: {other:?}{activity}"))
            }
        }
    }

    /// Runs one execution; never panics the runtime; the worker's death is
    /// `host_fault{worker_died}` (REQ-ARCH-008).
    pub fn execute(&self, execution: Execution, cancel: Cancellation) -> ExecutionOutcome {
        let started = Instant::now();
        let mut live = self.live.recovered();
        let _ = started;
        // The lock makes this the one execution in flight; the log thread
        // writes the worker's lines in the span current here (the step's).
        let _in_flight = self.reader_span.begin();
        // A worker made for one task (REQ-CONF-006) does not serve another: it
        // ends, and the execution gets a worker of its own task.
        if self.per_task()
            && live
                .as_ref()
                .is_some_and(|l| l.task != Some(execution.task_id))
            && let Some(other) = live.take()
        {
            self.end_live(other);
        }
        if live.is_none() {
            let count = *self
                .restarts
                .recovered()
                .get(&execution.task_id)
                .unwrap_or(&0);
            if count > LIM_X3_RESTARTS {
                return fault(HostFaultDetail::Unavailable, started, None);
            }
            match self.spawn(Some(&execution)) {
                Ok(l) => *live = Some(l),
                Err(detail) => {
                    tracing::warn!(target: "mimlys_worker", "spawn failed: {detail}");
                    return fault(HostFaultDetail::Unavailable, started, None);
                }
            }
        }
        let outcome = {
            let l = live.as_mut().expect("spawned");
            // The execution's clock starts when the request leaves; the spawn above is not the execution's time.
            run_one(l, &execution, &cancel, Instant::now())
        };
        if outcome.died {
            // The worker is gone: drop it and count the restart for the task.
            if let Some(mut l) = live.take() {
                l.child.kill_tree();
            }
            *self
                .restarts
                .recovered()
                .entry(execution.task_id)
                .or_insert(0) += 1;
        }
        outcome.outcome
    }

    /// The task has ended: the restarts counted for it (LIM-X3) go with it, so that a process
    /// that lives for many tasks keeps a count for each task that is alive and none for the ones
    /// that are over.
    pub fn forget_task(&self, task_id: TaskId) {
        self.restarts.recovered().remove(&task_id);
    }

    /// The restarts counted for the task: the worker's deaths in its executions (a test's seam
    /// for LIM-X3).
    pub fn restarts_of(&self, task_id: TaskId) -> u32 {
        self.restarts
            .recovered()
            .get(&task_id)
            .copied()
            .unwrap_or(0)
    }

    /// Kills the worker without a shutdown, for the death tests.
    pub fn kill_for_test(&self) {
        if let Some(l) = self.live.recovered().as_mut() {
            l.child.kill_tree();
        }
    }

    /// Ends the worker; the tree is terminated (REQ-CONF-009).
    pub fn shutdown(&self) {
        if let Some(l) = self.live.recovered().take() {
            self.end_live(l);
        }
    }

    /// Ends a live worker: a shutdown request, the tree terminated if it does
    /// not end within LIM-O2, its record and its cgroup removed.
    fn end_live(&self, mut l: Live) {
        let _ = self.pid.compare_exchange(
            l.child.id(),
            0,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        );
        #[cfg(windows)]
        if let Some(job) = l.child.tree_job() {
            let _ = self.job.compare_exchange(
                job.raw(),
                0,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            );
        }
        let _ = write_frame(&mut l.stdin, &Request::Shutdown, l.frame_limit);
        if !l.child.wait_within(Duration::from_millis(LIM_O2_CANCEL_MS)) {
            l.child.kill_tree();
        }
        if let Some(path) = &self.config.record {
            let _ = std::fs::remove_file(path);
        }
        #[cfg(target_os = "linux")]
        if let Some(dir) = &l.cgroup {
            // Empty now that the tree is gone; a populated cgroup refuses, and the next start reaps it.
            let _ = crate::confine::linux::kill_cgroup(dir);
            let _ = crate::confine::linux::remove_cgroup(dir);
        }
    }

    /// Whether a worker is made for one task (REQ-CONF-006): where the
    /// platform lets a process apply its confinement once and for its tools
    /// too (macOS: one Seatbelt profile, no second one; Windows: the token the
    /// tools inherit, which carries the task's capability), the write set of
    /// that confinement is one task's workspace, so a worker serves one task at
    /// a time and is replaced when another task's execution comes. Elsewhere
    /// (Linux: a layer made for each tool) one worker serves every task. Test builds can choose it on any platform with
    /// `MIMLYS_PROBE_WORKER_PER_TASK`, and a test can ask for it on a handle
    /// ([`Worker::bind_to_task`]).
    fn per_task(&self) -> bool {
        self.per_task.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The specification with a marker of its own for the worker about to be
    /// made (macOS: handoff 011p), never one that an earlier worker had, so
    /// that the members of one worker are told from every other process by
    /// the rule that only its profile holds.
    fn with_marker(
        &self,
        spec: Option<crate::confine::ConfinementSpec>,
    ) -> Result<Option<crate::confine::ConfinementSpec>, String> {
        let Some(mut spec) = spec else {
            return Ok(None);
        };
        if self.markers.load(std::sync::atomic::Ordering::Relaxed) {
            spec.marker = Some(
                crate::confine::macos::fresh_marker()
                    .map_err(|e| format!("cannot make the worker's marker: {e}"))?,
            );
        }
        Ok(Some(spec))
    }

    /// What the last verification of the sweep from outside the sandbox found
    /// (macOS; handoff 011p, item 4): `status` says so when it is unavailable.
    pub fn outside_sweep(&self) -> OutsideSweep {
        self.outside.recovered().clone()
    }

    /// Makes the verification of the sweep from outside fail, by making the
    /// known member's answer wrong; for tests (macOS).
    pub fn fail_outside_verification_for_test(&self, on: bool) {
        self.verify_wrong
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// The verification at each start (handoff 011p, item 4): with the worker
    /// just started as the known member and the runtime as the known outsider,
    /// the test must tell them apart before the runtime relies on it. If it
    /// does, the worker's end is followed by the sweep from outside; if not,
    /// the reason is kept for `status`, a line is logged at `warn`, and the
    /// worker's own sweeper alone runs, as in 0.10. Neither case changes the tier.
    #[cfg(target_os = "macos")]
    fn verify_outside(&self, live: &mut Live) {
        let Some(marker) = live.marker.clone() else {
            return;
        };
        if self.verify_member(live.child.id() as i32, &marker) {
            live.child.arm_outside_sweep();
        }
    }

    /// The verification on a known member (`pid`, a worker of this handle that
    /// is alive) and the runtime as the known outsider; keeps what it found for
    /// `status` and says whether the test holds.
    #[cfg(target_os = "macos")]
    fn verify_member(&self, pid: i32, marker: &str) -> bool {
        let seam = crate::confine::macos::outside::Seam {
            wrong_member: self.verify_wrong.load(std::sync::atomic::Ordering::Relaxed),
        };
        match crate::confine::macos::outside::verify(pid, marker, seam) {
            Ok(()) => {
                *self.outside.recovered() = OutsideSweep::Verified;
                true
            }
            Err(reason) => {
                tracing::warn!(
                    target: "mimlys_worker",
                    "the sweep outside the sandbox is unavailable: {reason}"
                );
                *self.outside.recovered() = OutsideSweep::Unavailable(reason);
                false
            }
        }
    }

    /// No verification off macOS.
    #[cfg(not(target_os = "macos"))]
    fn verify_member(&self, _pid: i32, _marker: &str) -> bool {
        false
    }

    /// No sweep from outside the sandbox on this platform.
    #[cfg(not(target_os = "macos"))]
    fn verify_outside(&self, _live: &mut Live) {}

    /// Makes each worker's specification carry a marker, or not (it does on
    /// macOS); for tests, which can ask for it on any platform.
    pub fn make_markers(&self, on: bool) {
        self.markers.store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// Makes this handle's workers per task, or not (see `per_task`); for tests.
    pub fn bind_to_task(&self, on: bool) {
        self.per_task
            .store(on, std::sync::atomic::Ordering::Relaxed);
    }

    /// The specification for the worker that serves `execution`: narrowed to
    /// its task when workers are made per task, the configured one otherwise.
    fn spec_for(
        &self,
        execution: &Execution,
    ) -> Result<Option<crate::confine::ConfinementSpec>, String> {
        let Some(base) = &self.config.spec else {
            return Ok(None);
        };
        if !self.per_task() {
            return Ok(Some(base.clone()));
        }
        let tree = PathBuf::from(&execution.workspace_root);
        let tmp = tree.parent().map(|dir| dir.join("tmp")).unwrap_or_default();
        crate::confine::task_spec(base, &tree, &tmp).map(Some)
    }

    /// Writes the live worker's record for a later runtime to reap it (REQ-CONF-009).
    fn write_record(&self, live: &Live) {
        let Some(path) = &self.config.record else {
            return;
        };
        let pid = live.child.id();
        #[cfg(target_os = "linux")]
        let start_time = start_time_of(pid);
        #[cfg(not(target_os = "linux"))]
        let start_time = None;
        let record = WorkerRecord {
            pid,
            start_time,
            cgroup: live.cgroup.clone(),
            marker: live.marker.clone(),
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, serde_json::to_string(&record).expect("serializes"));
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct RunResult {
    outcome: ExecutionOutcome,
    died: bool,
}

/// How long the runtime waits for the worker's answer to one execution,
/// counted from the moment the request leaves (handoff 011n item 10; the CI
/// flake "no termination recorded"): the execution's deadline, then **two**
/// LIM-O2. The worker starts a host tool's own clock only after the request
/// has been decoded, the command resolved and the process spawned, which is
/// the first LIM-O2; and when that clock runs out the worker ends the tool's
/// tree, which may take up to LIM-O2 (clause K), the second, before it answers.
/// With the single LIM-O2 this budget had, a tool whose tree took most of
/// LIM-O2 to end was answered for after the runtime had killed the worker. The
/// alternative, a frame from the worker saying that its deadline has been
/// reached, would still need this bound for a worker that never says so, and
/// adds a message to the protocol for the same worst case.
pub(crate) fn answer_budget(deadline_ms: i64) -> Duration {
    Duration::from_millis(deadline_ms.max(0) as u64 + 2 * LIM_O2_CANCEL_MS)
}

/// What an execution whose worker did not answer within its budget is
/// recorded as (handoff 011n item 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unanswered {
    /// The worker is lost: it exited before answering, or did not take a
    /// cancellation, so what became of the execution is not known.
    WorkerDied,
    /// The execution's deadline had passed and the worker, alive, did not
    /// answer in the time left for its tree kill: the execution ran out of
    /// time, which is what is recorded (`deadline`), with a note; the worker is
    /// ended all the same.
    Deadline,
}

/// The verdict on a worker that has not answered within [`answer_budget`]:
/// `Deadline` only when the worker is still alive, nobody asked for a
/// cancellation (a worker that does not take a cancel is lost) and the
/// execution's own deadline has passed; else `WorkerDied`.
pub(crate) fn unanswered(
    worker_exited: bool,
    cancel_requested: bool,
    elapsed: Duration,
    deadline: Duration,
) -> Unanswered {
    if !worker_exited && !cancel_requested && elapsed >= deadline {
        Unanswered::Deadline
    } else {
        Unanswered::WorkerDied
    }
}

/// Logs, at `debug`, each frame that arrives from the worker while an
/// execution is waited for, with the time since the request left, so that a
/// failure like "no termination recorded" has its timing (handoff 011n
/// item 10). A timeout of the poll is not a frame and logs nothing.
fn log_frame(
    received: &Result<Result<Response, FrameError>, RecvTimeoutError>,
    execution: &Execution,
    started: Instant,
) {
    let after = started.elapsed().as_millis();
    let waiting = execution.execution_id;
    match received {
        Ok(Ok(Response::ExecutionRecord {
            execution_id,
            termination,
            metrics,
            ..
        })) => tracing::debug!(
            target: "mimlys_worker",
            "frame from the worker after {after} ms: execution_record for {execution_id} (waiting for {waiting}): {termination:?}, the worker measured {} ms",
            metrics.wall_ms
        ),
        Ok(Ok(Response::Error { detail })) => tracing::debug!(
            target: "mimlys_worker",
            "frame from the worker after {after} ms: error ({detail}) (waiting for {waiting})"
        ),
        Ok(Ok(Response::ProbeResult { .. })) => tracing::debug!(
            target: "mimlys_worker",
            "frame from the worker after {after} ms: probe_result (waiting for {waiting})"
        ),
        Ok(Err(e)) => tracing::debug!(
            target: "mimlys_worker",
            "the worker's output ended or broke after {after} ms: {e} (waiting for {waiting})"
        ),
        Err(RecvTimeoutError::Disconnected) => tracing::debug!(
            target: "mimlys_worker",
            "the reader of the worker's output is gone after {after} ms (waiting for {waiting})"
        ),
        Err(RecvTimeoutError::Timeout) => {}
    }
}

fn run_one(
    live: &mut Live,
    execution: &Execution,
    cancel: &Cancellation,
    started: Instant,
) -> RunResult {
    let request = Request::Execute {
        execution_id: execution.execution_id,
        action_id: execution.action_id,
        tool: execution.tool.clone(),
        arguments: execution.arguments.clone(),
        effect: execution.effect,
        deadline_ms: execution.deadline_ms,
        workspace_root: execution.workspace_root.clone(),
        read_only: execution.read_only,
        replay: execution.replay.clone(),
    };
    if write_frame(&mut live.stdin, &request, live.frame_limit).is_err() {
        return RunResult {
            outcome: fault(HostFaultDetail::WorkerDied, started, None),
            died: true,
        };
    }
    let deadline = Duration::from_millis(execution.deadline_ms.max(0) as u64);
    let budget = answer_budget(execution.deadline_ms);
    tracing::debug!(
        target: "mimlys_worker",
        "request sent for execution {} ({}): deadline {} ms, the runtime waits {} ms for the answer",
        execution.execution_id,
        execution.tool,
        deadline.as_millis(),
        budget.as_millis()
    );
    let mut cancel_sent_at: Option<Instant> = None;
    loop {
        if cancel.is_cancelled() && cancel_sent_at.is_none() {
            let _ = write_frame(
                &mut live.stdin,
                &Request::Cancel {
                    execution_id: execution.execution_id,
                },
                live.frame_limit,
            );
            cancel_sent_at = Some(Instant::now());
        }
        let overdue = started.elapsed() > budget
            || cancel_sent_at
                .is_some_and(|t| t.elapsed() > Duration::from_millis(LIM_O2_CANCEL_MS));
        if overdue {
            // Exited already (a crash the frame reader has not reported yet)
            // or unresponsive: the log says which, with the status when there is one.
            let exited = live.child.try_wait();
            let worker_exited = matches!(exited, Ok(Some(_)));
            let note = match exited {
                Ok(Some(status)) => format!("the worker exited before answering: {status}"),
                _ => {
                    if let Some(sample) = stack_sample(live.child.id()) {
                        tracing::warn!(target: "mimlys_worker", "stack sample of the unresponsive worker:\n{sample}");
                    }
                    match cancel_sent_at {
                        Some(_) => {
                            "the worker did not take the cancellation within LIM-O2".to_owned()
                        }
                        None => format!(
                            "the worker did not answer within {} ms (the deadline of {} ms and two LIM-O2)",
                            budget.as_millis(),
                            deadline.as_millis()
                        ),
                    }
                }
            };
            live.child.kill_tree();
            let verdict = unanswered(
                worker_exited,
                cancel_sent_at.is_some(),
                started.elapsed(),
                deadline,
            );
            return RunResult {
                outcome: match verdict {
                    Unanswered::WorkerDied => {
                        fault(HostFaultDetail::WorkerDied, started, Some(&note))
                    }
                    Unanswered::Deadline => deadline_fault(started, &note),
                },
                died: true,
            };
        }
        let received = live.frames.recv_timeout(Duration::from_millis(50));
        log_frame(&received, execution, started);
        match received {
            Ok(Ok(Response::ExecutionRecord {
                execution_id,
                termination,
                payload,
                stdout,
                stderr,
                notices,
                metrics,
            })) if execution_id == execution.execution_id => {
                let failure = match &termination {
                    Termination::Cancelled => None,
                    other => FailureCause::from_termination(other),
                };
                return RunResult {
                    outcome: ExecutionOutcome {
                        termination,
                        failure,
                        payload,
                        full_payload: None,
                        stdout,
                        stderr,
                        notices,
                        metrics,
                    },
                    died: false,
                };
            }
            Ok(Ok(Response::Error { detail })) => {
                tracing::warn!(target: "mimlys_worker", "worker error: {detail}");
                return RunResult {
                    outcome: fault(HostFaultDetail::Unavailable, started, Some(&detail)),
                    died: false,
                };
            }
            Ok(Ok(_)) => continue,
            Ok(Err(FrameError::Eof)) | Err(RecvTimeoutError::Disconnected) => {
                // Its output closed: the exit status, when it ends within LIM-O2, says how.
                let note = if live
                    .child
                    .wait_within(Duration::from_millis(LIM_O2_CANCEL_MS))
                {
                    match live.child.try_wait() {
                        Ok(Some(status)) => format!("the worker exited: {status}"),
                        _ => "the worker closed its output".to_owned(),
                    }
                } else {
                    "the worker closed its output and did not exit within LIM-O2".to_owned()
                };
                return RunResult {
                    outcome: fault(HostFaultDetail::WorkerDied, started, Some(&note)),
                    died: true,
                };
            }
            Ok(Err(e)) => {
                tracing::warn!(target: "mimlys_worker", "protocol: {e}");
                live.child.kill_tree();
                return RunResult {
                    outcome: fault(HostFaultDetail::WorkerDied, started, Some(&e.to_string())),
                    died: true,
                };
            }
            Err(RecvTimeoutError::Timeout) => continue,
        }
    }
}

/// A stack sample of a worker that does not answer, for the log of debug
/// builds on macOS (`/usr/bin/sample`); nowhere else.
#[cfg(all(target_os = "macos", debug_assertions))]
fn stack_sample(pid: u32) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/sample")
        .args([&pid.to_string(), "1", "-mayDie"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let graph = text
        .split("\nTotal number in stack")
        .next()
        .unwrap_or(&text)
        .split("\nBinary Images:")
        .next()
        .unwrap_or(&text);
    // Rust's v0-mangled names are long; their readable part is at the end.
    let shortened: Vec<String> = graph
        .lines()
        .map(|line| {
            line.split(' ')
                .map(|tok| {
                    if tok.starts_with("_R") && tok.len() > 80 {
                        let tail: String = tok
                            .chars()
                            .rev()
                            .take(72)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect();
                        format!("…{tail}")
                    } else {
                        tok.to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    Some(shortened.join("\n").chars().take(120_000).collect())
}

#[cfg(not(all(target_os = "macos", debug_assertions)))]
fn stack_sample(_pid: u32) -> Option<String> {
    None
}

/// The mandatory clauses a worker's own report (by letter, as it sends it)
/// does not meet, as `F: reason` lines; empty when the report is enough to
/// run a host tool. Used by the runtime on a worker it has spawned, and by
/// the worker on itself (REQ-SEC-003).
pub fn report_shortfall(
    clauses: &BTreeMap<String, ClauseState>,
    accepted: &[Clause],
    exempt: &[Clause],
) -> Vec<String> {
    let probe = Probe {
        cpu: None,
        clauses: Clause::ALL
            .iter()
            .map(|c| {
                let state = clauses
                    .get(&c.letter().to_string())
                    .cloned()
                    .unwrap_or_else(|| ClauseState::unavailable("not reported"));
                (*c, state)
            })
            .collect(),
    };
    probe.short_of_mandatory(accepted, exempt)
}

/// An execution whose worker did not answer after its deadline had passed,
/// recorded as `deadline` (handoff 011n item 10), the note in the log: nothing
/// but the time is known of it, no output survived the worker.
fn deadline_fault(started: Instant, note: &str) -> ExecutionOutcome {
    tracing::warn!(
        target: "mimlys_worker",
        "{note}; the deadline had passed, so the execution is recorded as deadline and the worker is replaced"
    );
    ExecutionOutcome {
        termination: Termination::Deadline,
        failure: FailureCause::from_termination(&Termination::Deadline),
        // The payload a worker's own record of a deadline carries.
        payload: serde_json::json!({ "termination": "deadline" }),
        full_payload: None,
        stdout: Vec::new(),
        stderr: Vec::new(),
        notices: Vec::new(),
        metrics: ExecutionMetrics {
            wall_ms: started.elapsed().as_millis() as i64,
            ..ExecutionMetrics::default()
        },
    }
}

fn fault(detail: HostFaultDetail, started: Instant, note: Option<&str>) -> ExecutionOutcome {
    if let Some(n) = note {
        tracing::warn!(target: "mimlys_worker", "{n}");
    }
    ExecutionOutcome {
        termination: Termination::HostFault { detail },
        failure: Some(FailureCause::SandboxFault { detail }),
        payload: serde_json::Value::Null,
        full_payload: None,
        stdout: Vec::new(),
        stderr: Vec::new(),
        notices: Vec::new(),
        metrics: ExecutionMetrics {
            wall_ms: started.elapsed().as_millis() as i64,
            ..ExecutionMetrics::default()
        },
    }
}

/// Reads a child's stream to its end on a thread; the receiver gets the text once.
/// As [`drain`], but the first line is delivered as soon as it is read, and
/// the rest when the stream ends: for a worker that answers and then waits.
fn drain_first_line<R: std::io::Read + Send + 'static>(
    stream: Option<R>,
) -> (
    std::sync::mpsc::Receiver<String>,
    std::sync::mpsc::Receiver<String>,
) {
    let (first_tx, first_rx) = channel();
    let (rest_tx, rest_rx) = channel();
    if let Some(s) = stream {
        std::thread::spawn(move || {
            let mut reader = BufReader::new(s);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                let _ = first_tx.send(line);
            }
            let mut rest = String::new();
            let _ = std::io::Read::read_to_string(&mut reader, &mut rest);
            let _ = rest_tx.send(rest);
        });
    }
    (first_rx, rest_rx)
}

fn drain<R: std::io::Read + Send + 'static>(
    stream: Option<R>,
) -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = channel();
    if let Some(mut s) = stream {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = s.read_to_string(&mut text);
            let _ = tx.send(text);
        });
    }
    rx
}

/// The tail of a worker's standard error for a reason string, bounded.
fn stderr_note(err: &str) -> String {
    let t = err.trim();
    if t.is_empty() {
        return String::new();
    }
    let tail: String = t
        .chars()
        .rev()
        .take(1_500)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("; worker stderr: {tail}")
}

/// The worker's environment (clause E): a marker and, in debug builds, the
/// probe-failure injection of REQ-TEST-013 forwarded from the runtime's.
fn worker_env() -> Vec<(String, String)> {
    let mut env = vec![("MIMLYS_WORKER".to_owned(), "1".to_owned())];
    // Windows: the system root is part of the platform, not of the user's
    // environment; without it the loader and `cmd`-free spawns still work,
    // but toolchains do not. Forwarded by name only.
    if cfg!(windows)
        && let Ok(root) = std::env::var("SystemRoot")
    {
        env.push(("SystemRoot".to_owned(), root));
    }
    if cfg!(debug_assertions) {
        for name in [
            "MIMLYS_PROBE_FAIL",
            "MIMLYS_PROBE_BEST_EFFORT",
            "MIMLYS_PROBE_NO_CGROUP",
            "MIMLYS_PROBE_CGROUP_BASE",
            "MIMLYS_PROBE_MAX_LANDLOCK_ABI",
            "MIMLYS_PROBE_FAIL_SERVING",
            "MIMLYS_PROBE_NO_TREE_KILL",
            "MIMLYS_PROBE_WAIT_ERROR",
            "MIMLYS_PROBE_TREE_KILL_DELAY_MS",
            // The panic seam (`mimlys_core::debug_seam`): the worker's own place is
            // `worker_execution`.
            "MIMLYS_DEBUG_PANIC_AT",
        ] {
            if let Ok(v) = std::env::var(name) {
                env.push((name.to_owned(), v));
            }
        }
    }
    env
}

/// The clause a worker reports about itself, merged by the spawn side.
pub fn worker_side_clauses(
    no_new_privs: bool,
    env_explicit: bool,
) -> BTreeMap<Clause, ClauseState> {
    let mut m = BTreeMap::new();
    m.insert(
        Clause::Privilege,
        if no_new_privs {
            ClauseState::ENFORCED
        } else {
            ClauseState::Unavailable {
                reason: "no_new_privs not set".into(),
            }
        },
    );
    m.insert(
        Clause::Environment,
        if env_explicit {
            ClauseState::ENFORCED
        } else {
            ClauseState::Unavailable {
                reason: "environment inherited".into(),
            }
        },
    );
    m
}

/// Writes a line to the worker's log (its standard error).
pub fn log(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

#[cfg(test)]
mod tests;
