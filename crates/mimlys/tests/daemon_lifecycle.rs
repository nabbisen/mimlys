//! The daemon's lifecycle and its socket (RFC 014, Amendment 1; external design §19.5;
//! REQ-CLI-008, REQ-SEC-016, REQ-PERS-014): `mimlys daemon start | stop | status`, the socket's
//! modes, the store's lock held by the daemon, the idle exit, a dead daemon.
//!
//! Each test environment owns one registry (and so one socket, or one pipe's name), one data
//! directory and its own daemon, which the environment stops when it is dropped. The tests of a
//! socket's modes, its directory and its path are Unix's; those of a pipe's user, on Windows, are in
//! the same file beside them.

use serde_json::Value;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

mod common;
use common::run_bounded;

struct Env {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

impl Env {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let script = data.path().join("script.json");
        std::fs::write(&script, r#"[{"decision": "complete", "summary": "done"}]"#).unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 1\n[runtime]\ndata_dir = {:?}\n[backend]\nkind = \"fake\"\nscript = {:?}\n",
                data.path().join("data").to_string_lossy(),
                script.to_string_lossy(),
            ),
        )
        .unwrap();
        Self {
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"));
        cmd
    }

    fn run(&self, args: &[&str]) -> common::Bounded {
        run_bounded(&mut self.command(args), self.data.path())
    }

    fn run_with(&self, args: &[&str], envs: &[(&str, &str)]) -> common::Bounded {
        let mut cmd = self.command(args);
        for (k, v) in envs {
            cmd.env(k, v);
        }
        run_bounded(&mut cmd, self.data.path())
    }

    /// `daemon status --json`'s daemon object.
    fn status(&self) -> Value {
        let out = self.run(&["--json", "daemon", "status"]);
        assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
        serde_json::from_str::<Value>(out.stdout.trim()).unwrap()["daemon"].clone()
    }

    fn socket_dir(&self) -> PathBuf {
        self.registry.path()
    }

    /// What the daemon leaves in the registry's directory: every socket file (Unix), whatever
    /// its name, and, on Windows, where a pipe is no file, its record. For a look at all that is
    /// there; a wait for a daemon that serves is [`Env::serving`].
    fn sockets(&self) -> Vec<PathBuf> {
        let extension = if cfg!(unix) { "sock" } else { "daemon" };
        std::fs::read_dir(self.socket_dir())
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|e| e == extension))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether a daemon's socket is at its final name, `d-<hash>.sock` (external design §19.5),
    /// and not only under the name it is bound as, `n-<hash>.sock`; on Windows, its record.
    fn serving(&self) -> bool {
        self.sockets().iter().any(|path| {
            cfg!(windows)
                || path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("d-"))
        })
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        // A daemon a test left is stopped; one that does not stop is killed by its pid.
        let status = self.run(&["--json", "daemon", "status"]);
        let pid = serde_json::from_str::<Value>(status.stdout.trim())
            .ok()
            .and_then(|v| v["daemon"]["pid"].as_u64());
        let _ = self.run(&["daemon", "stop"]);
        if let Some(pid) = pid.and_then(|p| u32::try_from(p).ok()) {
            std::thread::sleep(Duration::from_millis(200));
            common::kill_pid(pid);
        }
    }
}

fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < limit {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    done()
}

/// REQ-CLI-008: `daemon start` detaches and returns when the daemon answers; `status` says what
/// it is; `stop` ends it, with nothing to pause; then no daemon runs and its socket and record are
/// gone.
#[test]
fn req_cli_008_start_status_stop() {
    let env = Env::new();
    let none = env.status();
    assert_eq!(none["running"], false, "{none}");

    let started = env.run(&["--json", "daemon", "start"]);
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    let started: Value = serde_json::from_str(started.stdout.trim()).unwrap();
    assert_eq!(started["daemon"]["running"], true);
    assert_eq!(started["daemon"]["already_running"], false);
    let pid = started["daemon"]["pid"].as_u64().unwrap();

    let status = env.status();
    assert_eq!(status["running"], true);
    assert_eq!(status["pid"].as_u64().unwrap(), pid);
    assert_eq!(status["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(status["same_configuration"], true);
    assert_eq!(status["running_tasks"], serde_json::json!([]));
    if cfg!(unix) {
        assert!(status["socket"].as_str().unwrap().ends_with(".sock"));
    } else {
        // A pipe, named from the user's SID and the data directory (external design §19.5).
        assert!(
            status["socket"]
                .as_str()
                .unwrap()
                .starts_with(r"\\.\pipe\mimlys-d-"),
            "{status}"
        );
    }
    // Its log is a file under the data directory.
    let log = PathBuf::from(status["log"].as_str().unwrap());
    assert!(log.starts_with(env.data.path().join("data")), "{log:?}");
    assert!(log.is_file());

    // Started again, it is the same daemon.
    let again = env.run(&["--json", "daemon", "start"]);
    let again: Value = serde_json::from_str(again.stdout.trim()).unwrap();
    assert_eq!(again["daemon"]["already_running"], true);
    assert_eq!(again["daemon"]["pid"].as_u64().unwrap(), pid);

    let stopped = env.run(&["--json", "daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    let stopped: Value = serde_json::from_str(stopped.stdout.trim()).unwrap();
    assert_eq!(stopped["daemon"]["pid"].as_u64().unwrap(), pid);
    assert_eq!(stopped["daemon"]["paused"], serde_json::json!([]));
    assert!(env.sockets().is_empty(), "{:?}", env.sockets());
    assert_eq!(env.status()["running"], false);
    // The daemon's record in the registry went with it.
    let records: Vec<_> = std::fs::read_dir(env.socket_dir())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("daemon-"))
        .collect();
    assert!(records.is_empty(), "{records:?}");
}

/// REQ-CLI-008, external design §19.5 (found by the served run on `windows-latest`, handoff 014d):
/// **`daemon start` returns when it has started the daemon, though its caller reads its output through
/// pipes.** A process made with inheritable handles inherits every inheritable handle of its parent, so
/// the daemon held the caller's pipes open for as long as it lived, and a caller that reads to the end
/// of the stream (`Command::output`, a script capturing the output) waited for the daemon to end.
/// (`mutation: the standard handles left inheritable`)
#[test]
fn req_cli_008_a_start_whose_output_is_read_through_pipes_returns_when_start_does() {
    let env = Env::new();
    let mut command = env.command(&["daemon", "start"]);
    command.stdin(std::process::Stdio::null());
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let _ = tx.send(command.output());
    });
    let out = rx
        .recv_timeout(Duration::from_secs(90))
        .expect("`daemon start` did not return: the daemon holds its output pipes")
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = reader.join();
    assert_eq!(env.status()["running"], true);
}

/// REQ-SEC-016: the socket is of mode 0600, in a directory of mode 0700; the daemon is recorded
/// in the registry by a file an older release does not read as an entry.
#[test]
fn req_sec_016_the_socket_is_0600_in_a_0700_directory_and_the_daemon_is_recorded() {
    let env = Env::new();
    assert_eq!(env.run(&["daemon", "start"]).code(), 0);
    let sockets = env.sockets();
    assert_eq!(sockets.len(), 1, "{sockets:?}");
    #[cfg(unix)]
    {
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&sockets[0]), 0o600);
        assert_eq!(mode(&env.socket_dir()), 0o700);
        let name = sockets[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(name.starts_with("d-") && name.len() == 19, "{name}");
    }
    // The record: `daemon-<id>.daemon` with its lock file; no `.entry`, which an older release
    // would call unusable and remove.
    let mut names: Vec<String> = std::fs::read_dir(env.socket_dir())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert!(
        names
            .iter()
            .any(|n| n.starts_with("daemon-") && n.ends_with(".daemon")),
        "{names:?}"
    );
    assert!(
        names
            .iter()
            .any(|n| n.starts_with("daemon-") && n.ends_with(".lock")),
        "{names:?}"
    );
    assert!(!names.iter().any(|n| n.ends_with(".entry")), "{names:?}");
}

/// REQ-PERS-014: the daemon holds the store's lock for its life; a runtime that writes and does
/// not go through it is refused, naming the holder's process.
#[test]
fn req_pers_014_a_command_that_writes_beside_the_daemon_is_refused_naming_it() {
    let env = Env::new();
    let started = env.run(&["--json", "daemon", "start"]);
    let pid = serde_json::from_str::<Value>(started.stdout.trim()).unwrap()["daemon"]["pid"]
        .as_u64()
        .unwrap();
    // Every command that writes goes through the daemon now (`model probe` since 014c-5,
    // `toolchain grant` and `revoke` since 014d-5). A runtime that does not find the daemon (on
    // Unix it looks in another registry directory; a Windows pipe is named by the user and the
    // data directory alone, so every client finds it) is an embedded one, and meets the lock.
    #[cfg(unix)]
    {
        let elsewhere = common::Registry::new();
        let refused = env.run_with(
            &["task", "pause", "no-such-task"],
            &[("MIMLYS_RUN_DIR", elsewhere.path().to_str().unwrap())],
        );
        assert_eq!(refused.code(), 1, "{}\n{}", refused.stdout, refused.stderr);
        assert!(
            refused.stderr.contains(&format!("runtime {pid}")),
            "{}",
            refused.stderr
        );
    }
    // A second daemon of the same store says who holds it, and exits.
    let second = env.run(&["daemon", "start", "--foreground"]);
    assert_eq!(second.code(), 1, "{}\n{}", second.stdout, second.stderr);
    assert!(
        second.stderr.contains(&format!("pid {pid}")),
        "{}",
        second.stderr
    );
}

/// REQ-CLI-008, LIM-O13: a daemon with no client and no task running, queued or waiting for the
/// user exits after its idle time (the test shortens it with the debug seam), removing its socket.
#[test]
fn req_cli_008_an_idle_daemon_exits_by_itself_and_says_so_in_its_log() {
    let env = Env::new();
    let started = env.run_with(
        &["--json", "daemon", "start"],
        // Long enough for `start` to greet the daemon before it idles out: on a loaded runner
        // (macOS x86_64 under Rosetta, `main`'s run 46119145949) 400 ms passed before the first
        // greeting, and `start` found a daemon that had ended: "its process ended with code 0".
        &[("MIMLYS_DAEMON_IDLE_MS", "4000")],
    );
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    let log = PathBuf::from(env.status()["log"].as_str().unwrap_or_default());
    assert!(
        wait_for(Duration::from_secs(60), || !env.serving()),
        "the daemon did not exit"
    );
    assert_eq!(env.status()["running"], false);
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text.contains("nothing to do for its idle time"), "{text}");
}

/// Starts a daemon, kills it (nothing closes its socket), and returns the socket it left.
#[cfg(unix)]
fn killed_daemon(env: &Env) -> PathBuf {
    let started = env.run_with(
        &["--json", "daemon", "start"],
        &[("MIMLYS_DAEMON_IDLE_MS", "60000")],
    );
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    let pid = serde_json::from_str::<Value>(started.stdout.trim()).unwrap()["daemon"]["pid"]
        .as_u64()
        .unwrap();
    let pid = u32::try_from(pid).unwrap();
    common::kill_pid(pid);
    assert!(wait_for(Duration::from_secs(30), || !common::pid_alive(
        pid
    )));
    // The lock goes with the process; the system may take a moment after the pid is gone.
    let data = env.data.path().join("data");
    assert!(wait_for(Duration::from_secs(30), || {
        mimlys_persist::lock_state(&data) == mimlys_persist::LockState::Free
    }));
    let left = env.sockets();
    assert_eq!(left.len(), 1, "the socket is left: {left:?}");
    left[0].clone()
}

#[cfg(unix)]
fn said_not_running(stderr: &str) -> usize {
    stderr.matches("daemon not running").count()
}

/// REQ-CLI-008, external design §19.5 (handoff 018g-2): **a command that takes no lock says
/// `daemon not running` once and leaves the dead daemon's socket**; so does one that cannot take
/// the lock; **an embedded command that writes removes it once the lock is its own**, though it
/// fails afterwards. (`mutation: the removal back before the lock is taken`)
#[cfg(unix)]
#[test]
fn req_cli_008_a_dead_daemons_socket_is_removed_by_who_holds_the_lock() {
    let env = Env::new();
    let socket = killed_daemon(&env);
    for reader in [
        ["daemon", "status"].as_slice(),
        &["daemon", "stop"],
        &["status"],
        &["daemon", "status"],
    ] {
        let out = env.run(reader);
        assert_eq!(out.code(), 0, "{reader:?} {}\n{}", out.stdout, out.stderr);
        assert_eq!(
            said_not_running(&out.stderr),
            1,
            "{reader:?} {}",
            out.stderr
        );
        assert!(!out.stderr.contains("runs embedded"), "{}", out.stderr);
        assert!(socket.exists(), "{reader:?} takes no lock");
    }
    // The store held by another: a command that would write cannot take the lock.
    {
        let _store = mimlys_persist::open(&env.data.path().join("data")).unwrap();
        let refused = env.run(&["task", "pause", "no-such-task"]);
        assert_eq!(refused.code(), 1, "{}\n{}", refused.stdout, refused.stderr);
        assert!(refused.stderr.contains("in use"), "{}", refused.stderr);
        assert!(socket.exists(), "the lock was never this command's");
    }
    // It takes the lock, and then fails: the socket has been removed already.
    let failed = env.run(&["task", "pause", "no-such-task"]);
    assert_eq!(failed.code(), 1, "{}\n{}", failed.stdout, failed.stderr);
    assert_eq!(said_not_running(&failed.stderr), 1, "{}", failed.stderr);
    assert!(failed.stderr.contains("runs embedded"), "{}", failed.stderr);
    assert!(!socket.exists(), "the stale socket was removed");
    let after = env.run(&["daemon", "status"]);
    assert_eq!(said_not_running(&after.stderr), 0, "{}", after.stderr);
}

/// REQ-CLI-008, external design §19.5 (handoff 018g-2): `daemon restart` over a dead daemon's
/// socket looks more than once, and says `daemon not running` once.
#[cfg(unix)]
#[test]
fn req_cli_008_a_restart_over_a_dead_daemons_socket_says_it_once() {
    let env = Env::new();
    let socket = killed_daemon(&env);
    let restarted = env.run_with(
        &["daemon", "restart"],
        &[("MIMLYS_DAEMON_IDLE_MS", "60000")],
    );
    assert_eq!(
        restarted.code(),
        0,
        "{}\n{}",
        restarted.stdout,
        restarted.stderr
    );
    assert_eq!(
        said_not_running(&restarted.stderr),
        1,
        "{}",
        restarted.stderr
    );
    assert_eq!(env.sockets(), vec![socket]);
}

/// REQ-CLI-008, REQ-SEC-016, external design §19.5 (handoff 018g-2): **the daemon removes a dead
/// daemon's socket itself**: `daemon start`, which takes no lock, leaves it to the daemon it
/// starts, which then serves at that path, the one socket there, mode 0600.
/// (`mutation: bind's removal of a stale final socket taken out`)
#[cfg(unix)]
#[test]
fn req_cli_008_daemon_start_over_a_killed_daemons_socket_succeeds() {
    let env = Env::new();
    let socket = killed_daemon(&env);
    let started = env.run_with(
        &["--json", "daemon", "start"],
        &[("MIMLYS_DAEMON_IDLE_MS", "60000")],
    );
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    assert_eq!(env.sockets(), vec![socket.clone()]);
    assert_eq!(
        std::fs::metadata(&socket).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(env.status()["running"], true);
}

/// A daemon of `env`, in the foreground, held between the mode of its socket and the rename to the
/// socket's path (the debug seam of handoff 018g): it goes on when [`Held::release`] removes the
/// file it wrote. It is killed when this is dropped, if it still runs.
#[cfg(unix)]
struct Held {
    child: std::process::Child,
    marker: PathBuf,
    errors: PathBuf,
}

#[cfg(unix)]
impl Held {
    /// Starts it, and returns once it is held.
    fn start(env: &Env) -> Self {
        let marker = env.data.path().join("held-before-the-rename");
        let errors = env.data.path().join("held-daemon.err");
        let mut command = env.command(&["daemon", "start", "--foreground"]);
        command
            .env("MIMLYS_HOLD_BEFORE_SOCKET_RENAME", &marker)
            .env("MIMLYS_DAEMON_IDLE_MS", "60000")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::fs::File::create(&errors).unwrap());
        let mut daemon = Self {
            child: command.spawn().unwrap(),
            marker,
            errors,
        };
        wait_for(Duration::from_secs(60), || {
            daemon.marker.exists() || daemon.child.try_wait().unwrap().is_some()
        });
        assert!(daemon.marker.exists(), "not held: {}", daemon.said());
        daemon
    }

    fn release(&self) {
        std::fs::remove_file(&self.marker).unwrap();
    }

    /// What it wrote to its standard error.
    fn said(&self) -> String {
        std::fs::read_to_string(&self.errors).unwrap_or_default()
    }

    /// Its exit code, once it has ended.
    fn ended(&mut self) -> Option<i32> {
        assert!(
            wait_for(Duration::from_secs(60), || self
                .child
                .try_wait()
                .unwrap()
                .is_some()),
            "the daemon did not end: {}",
            self.said()
        );
        self.child.wait().unwrap().code()
    }
}

#[cfg(unix)]
impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The socket's path beside the temporary one a held daemon bound: `d-<hash>.sock` for
/// `n-<hash>.sock`; and the temporary one, the only socket in the directory.
#[cfg(unix)]
fn held_names(env: &Env) -> (PathBuf, PathBuf) {
    let held = env.sockets();
    assert_eq!(held.len(), 1, "{held:?}");
    let name = held[0].file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("n-") && name.len() == 19, "{name}");
    let socket = held[0].with_file_name(name.replacen("n-", "d-", 1));
    (held[0].clone(), socket)
}

/// REQ-SEC-016, REQ-CLI-008, external design §19.5 (handoff 018g; seen on `main`, where a client
/// met the socket between its bind and its mode and said to remove it): **the socket appears at its
/// path whole.** Held before the rename, the daemon has nothing at the socket's path and its socket,
/// of mode 0600, under a temporary name; a client that looks then finds no daemon, and refuses
/// nothing. Renamed, the socket is at its path in mode 0600, and a client connects through that
/// name. (`mutation: the mode set after the rename`)
#[cfg(unix)]
#[test]
fn req_sec_016_the_socket_appears_at_its_path_whole() {
    let env = Env::new();
    let mut daemon = Held::start(&env);
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let (temporary, socket) = held_names(&env);
    assert!(
        std::fs::symlink_metadata(&socket).is_err(),
        "nothing is at the socket's path before the rename"
    );
    assert_eq!(mode(&temporary), 0o600, "{}", temporary.display());
    // (`status` asserts that the command exits 0: nothing was refused.)
    assert_eq!(env.status()["running"], false);

    daemon.release();
    assert!(
        wait_for(Duration::from_secs(60), || socket.exists()),
        "{}",
        daemon.said()
    );
    assert_eq!(env.sockets(), vec![socket.clone()]);
    assert_eq!(mode(&socket), 0o600);
    // A client connects through the final name: the socket stayed bound to its file. (The
    // daemon may be a moment from accepting when the name appears.)
    let mut status = Value::Null;
    assert!(
        wait_for(Duration::from_secs(30), || {
            let out = env.run(&["--json", "daemon", "status"]);
            status = serde_json::from_str::<Value>(out.stdout.trim())
                .map(|v| v["daemon"].clone())
                .unwrap_or_default();
            status["running"] == true
        }),
        "{status}\n{}",
        daemon.said()
    );
    assert_eq!(status["pid"].as_u64(), Some(u64::from(daemon.child.id())));
    assert_eq!(status["socket"].as_str(), socket.to_str(), "{status}");

    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    assert_eq!(daemon.ended(), Some(0), "{}", daemon.said());
    assert!(env.sockets().is_empty(), "{:?}", env.sockets());
}

/// REQ-CLI-008, external design §19.5 (handoff 018g): **a daemon that was killed before its rename
/// leaves its socket under the temporary name, and the next daemon removes it** and starts.
/// (`mutation: the stale temporary file not removed`)
#[cfg(unix)]
#[test]
fn req_cli_008_a_temporary_socket_a_killed_daemon_left_is_removed_by_the_next() {
    let env = Env::new();
    let daemon = Held::start(&env);
    let (temporary, socket) = held_names(&env);
    drop(daemon);
    assert_eq!(env.sockets(), vec![temporary], "it is left");

    let started = env.run_with(
        &["--json", "daemon", "start"],
        &[("MIMLYS_DAEMON_IDLE_MS", "60000")],
    );
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    assert_eq!(env.sockets(), vec![socket]);
    assert_eq!(env.status()["running"], true);
}

/// REQ-SEC-016, external design §19.5 (handoff 018g): a bind at the socket's path would fail on a
/// name that holds something, and a rename would replace it. **What appears there while the socket
/// is made is left as it is**: the daemon fails, saying which step, and leaves nothing under the
/// temporary name. (`mutation: the socket's path not looked at before the rename`; `mutation: the
/// temporary socket not removed when a step fails`)
#[cfg(unix)]
#[test]
fn req_sec_016_what_appears_at_the_sockets_path_before_the_rename_is_not_replaced() {
    let env = Env::new();
    let mut daemon = Held::start(&env);
    let (temporary, socket) = held_names(&env);
    std::fs::write(&socket, "not the daemon's").unwrap();
    daemon.release();
    assert_eq!(daemon.ended(), Some(1), "{}", daemon.said());
    let said = daemon.said();
    assert!(
        said.contains("cannot rename the socket") && said.contains("something is already there"),
        "{said}"
    );
    assert_eq!(
        std::fs::read_to_string(&socket).unwrap(),
        "not the daemon's"
    );
    assert!(
        std::fs::symlink_metadata(&temporary).is_err(),
        "the temporary socket was removed"
    );
}

/// A process a test spawned, its output in files, killed when dropped if it still runs.
struct Spawned {
    child: std::process::Child,
    out: PathBuf,
    err: PathBuf,
}

impl Spawned {
    fn start(env: &Env, name: &str, args: &[&str], envs: &[(&str, &std::ffi::OsStr)]) -> Self {
        let out = env.data.path().join(format!("{name}.out"));
        let err = env.data.path().join(format!("{name}.err"));
        let mut command = env.command(args);
        command
            .env("MIMLYS_DAEMON_IDLE_MS", "60000")
            .stdin(std::process::Stdio::null())
            .stdout(std::fs::File::create(&out).unwrap())
            .stderr(std::fs::File::create(&err).unwrap());
        for (k, v) in envs {
            command.env(k, v);
        }
        Self {
            child: command.spawn().unwrap(),
            out,
            err,
        }
    }

    fn stdout(&self) -> String {
        std::fs::read_to_string(&self.out).unwrap_or_default()
    }

    fn stderr(&self) -> String {
        std::fs::read_to_string(&self.err).unwrap_or_default()
    }

    /// Returns once the process has written the file `marker`.
    fn wait_for_marker(&mut self, marker: &std::path::Path) {
        wait_for(Duration::from_secs(120), || {
            marker.exists() || self.child.try_wait().unwrap().is_some()
        });
        assert!(
            marker.exists(),
            "{}: {}\n{}",
            marker.display(),
            self.stdout(),
            self.stderr()
        );
    }

    /// Its exit code, once it has ended.
    fn ended(&mut self) -> Option<i32> {
        assert!(
            wait_for(Duration::from_secs(120), || self
                .child
                .try_wait()
                .unwrap()
                .is_some()),
            "it did not end: {}\n{}",
            self.stdout(),
            self.stderr()
        );
        self.child.wait().unwrap().code()
    }
}

impl Drop for Spawned {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A first daemon that serves, and its pid.
fn first_daemon(env: &Env) -> u64 {
    let started = env.run_with(
        &["--json", "daemon", "start"],
        &[("MIMLYS_DAEMON_IDLE_MS", "60000")],
    );
    assert_eq!(started.code(), 0, "{}\n{}", started.stdout, started.stderr);
    serde_json::from_str::<Value>(started.stdout.trim()).unwrap()["daemon"]["pid"]
        .as_u64()
        .unwrap()
}

/// A second daemon of the same store, started while the first holds it, that waits for the store
/// (the debug seam) as the loser of two on-demand starts does. It is waiting when this returns.
fn waiting_daemon(env: &Env, envs: &[(&str, &std::ffi::OsStr)]) -> Spawned {
    let waiting = env.data.path().join("waiting-for-the-store");
    let mut all = vec![("MIMLYS_DAEMON_WAITS_FOR_THE_STORE", waiting.as_os_str())];
    all.extend_from_slice(envs);
    let mut second = Spawned::start(env, "second", &["daemon", "start", "--foreground"], &all);
    second.wait_for_marker(&waiting);
    second
}

/// `daemon stop` (or `restart`), held once the first daemon has answered it (the debug seam), so
/// that the test says who holds the store before the command looks. It goes on when `release`d.
fn held_stop(env: &Env, args: &[&str], wait_ms: Option<&str>) -> (Spawned, PathBuf) {
    let held = env.data.path().join("stop-held");
    let mut envs = vec![("MIMLYS_HOLD_STOP_BEFORE_WAIT", held.as_os_str())];
    if let Some(ms) = wait_ms {
        envs.push(("MIMLYS_DAEMON_STOP_WAIT_MS", std::ffi::OsStr::new(ms)));
    }
    let mut stop = Spawned::start(env, "stop", args, &envs);
    stop.wait_for_marker(&held);
    (stop, held)
}

fn release(held: &std::path::Path) {
    std::fs::remove_file(held).unwrap();
}

fn store_lock(env: &Env) -> mimlys_persist::LockState {
    mimlys_persist::lock_state(&env.data.path().join("data"))
}

/// REQ-CLI-008, external design §19.5 (handoff 018g-2; found beside 018g: the loser of two
/// on-demand starts took the store after `daemon stop`, which had reported the daemon stopped):
/// **`daemon stop` stops the daemon that took the store meanwhile too, names both, and says that
/// the daemon stopped only with the store's lock free**, in text and in `--json`.
/// (`mutation: a daemon that took the store is not stopped`)
#[test]
fn req_cli_008_stop_stops_a_daemon_that_was_waiting_for_the_store_and_names_both() {
    for json in [true, false] {
        let env = Env::new();
        let first = first_daemon(&env);
        let mut second = waiting_daemon(&env, &[]);
        let second_pid = u64::from(second.child.id());
        let args: &[&str] = if json {
            &["--json", "daemon", "stop"]
        } else {
            &["daemon", "stop"]
        };
        let (mut stop, held) = held_stop(&env, args, None);
        // The first has answered and ends; the second takes the store and serves.
        let mut status = Value::Null;
        assert!(
            wait_for(Duration::from_secs(60), || {
                let out = env.run(&["--json", "daemon", "status"]);
                status = serde_json::from_str::<Value>(out.stdout.trim())
                    .map(|v| v["daemon"].clone())
                    .unwrap_or_default();
                status["pid"].as_u64() == Some(second_pid)
            }),
            "{status}\n{}",
            second.stderr()
        );
        release(&held);
        assert_eq!(
            stop.ended(),
            Some(0),
            "{}\n{}",
            stop.stdout(),
            stop.stderr()
        );
        assert_eq!(store_lock(&env), mimlys_persist::LockState::Free);
        assert_eq!(second.ended(), Some(0), "{}", second.stderr());
        if json {
            let value: Value = serde_json::from_str(stop.stdout().trim()).unwrap();
            assert_eq!(
                value,
                serde_json::json!({"daemon": {
                    "running": false,
                    "pid": first,
                    "also_stopped": [second_pid],
                    "paused": [],
                    "queued": [],
                }})
            );
        } else {
            let text = stop.stdout();
            assert!(
                text.contains(&format!("(pid {first}) stopped"))
                    && text.contains(&format!(
                        "(pid {second_pid}) had taken the store while that one was stopping"
                    )),
                "{text}"
            );
        }
        assert_eq!(env.status()["running"], false);
    }
}

/// What a stop whose wait ran out says: exit 1, `unavailable`, `component: "daemon"`, the holder
/// named, no word that the daemon stopped, and a report with no `running`.
fn assert_still_held(stop: &mut Spawned, first: u64, holder: u64, restart: bool) {
    assert_eq!(
        stop.ended(),
        Some(1),
        "{}\n{}",
        stop.stdout(),
        stop.stderr()
    );
    let value: Value = serde_json::from_str(stop.stdout().trim()).unwrap();
    assert_eq!(value["error"]["kind"], "unavailable", "{value}");
    assert_eq!(value["error"]["detail"]["component"], "daemon", "{value}");
    let message = value["error"]["message"].as_str().unwrap();
    assert!(
        message.contains(&format!("still held by process {holder}"))
            && message.contains(&format!("pid {first}"))
            && message.contains("mimlys daemon status"),
        "{message}"
    );
    let mut expected = serde_json::json!({
        "pid": first,
        "paused": [],
        "queued": [],
        "holder_pid": holder,
    });
    if restart {
        expected["restarted"] = false.into();
    }
    assert_eq!(value["daemon"], expected, "{value}");
}

/// REQ-CLI-008, external design §19.5 (handoff 018g-2): **a store still held when the wait ends
/// fails the command, which names the holder and never reports `running: false`**: here a holder
/// that is no daemon (the test holds the store, as an embedded command would), for `stop` and for
/// `restart`, which starts nothing. (`mutation: running false reported after the wait ran out`)
#[test]
fn req_cli_008_stop_fails_naming_a_holder_that_keeps_the_store() {
    for restart in [false, true] {
        let env = Env::new();
        let first = first_daemon(&env);
        let verb = if restart { "restart" } else { "stop" };
        let (mut stop, held) = held_stop(&env, &["--json", "daemon", verb], Some("3000"));
        let data = env.data.path().join("data");
        let mut store = None;
        assert!(
            wait_for(Duration::from_secs(60), || {
                store = mimlys_persist::open(&data).ok();
                store.is_some()
            }),
            "the first daemon did not release the store"
        );
        release(&held);
        assert_still_held(&mut stop, first, u64::from(std::process::id()), restart);
        drop(store);
        assert_eq!(env.status()["running"], false);
    }
}

/// REQ-CLI-008, external design §19.5 (handoff 018g-2): **a second daemon that holds the store
/// past the wait and cannot be reached** (held before it renames its socket) fails the stop, which
/// names it. (Unix: the hold is the socket's.)
#[cfg(unix)]
#[test]
fn req_cli_008_stop_fails_naming_a_second_daemon_that_does_not_serve_in_time() {
    let env = Env::new();
    let first = first_daemon(&env);
    let marker = env.data.path().join("held-before-the-rename");
    let mut second = waiting_daemon(
        &env,
        &[("MIMLYS_HOLD_BEFORE_SOCKET_RENAME", marker.as_os_str())],
    );
    let second_pid = u64::from(second.child.id());
    let (mut stop, held) = held_stop(&env, &["--json", "daemon", "stop"], Some("3000"));
    second.wait_for_marker(&marker);
    release(&held);
    assert_still_held(&mut stop, first, second_pid, false);
}

/// REQ-SEC-016, external design §20: a directory that is not the user's own, mode 0700, is
/// refused before anything is sent: a registry directory of mode 0755.
#[cfg(unix)]
#[test]
fn req_sec_016_a_client_refuses_a_directory_that_is_not_0700() {
    let env = Env::new();
    assert_eq!(env.run(&["daemon", "start"]).code(), 0);
    let dir = env.socket_dir();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let refused = env.run(&["daemon", "status"]);
    assert_eq!(refused.code(), 1, "{}\n{}", refused.stdout, refused.stderr);
    assert!(
        refused.stderr.contains("mode 0755") && refused.stderr.contains("nothing was sent"),
        "{}",
        refused.stderr
    );
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
}

/// The uid the test makes "another user" of (the debug seam of `MIMLYS_PRETEND_UID`: CI has no
/// second account).
#[cfg(unix)]
fn other_uid() -> String {
    (rustix::process::geteuid().as_raw() + 1).to_string()
}

/// The user a peer is made "another user" of on Windows: a SID that is not the user's own (the seam
/// of `MIMLYS_PRETEND_SID`; CI has no second account).
#[cfg(windows)]
fn other_user() -> (&'static str, String) {
    ("MIMLYS_PRETEND_SID", "S-1-5-21-1-2-3-4".to_owned())
}

#[cfg(unix)]
fn other_user() -> (&'static str, String) {
    ("MIMLYS_PRETEND_UID", other_uid())
}

/// REQ-SEC-016, THR-39, external design §20: the check is mutual. **The daemon refuses a peer of
/// another user** before anything is sent or read: a daemon that takes its own user for another
/// than the client's closes the connection, says so in its log, and answers nothing.
#[test]
fn req_sec_016_the_daemon_refuses_a_peer_of_another_user() {
    let env = Env::new();
    let mut daemon = env
        .command(&["daemon", "start", "--foreground"])
        .env(other_user().0, other_user().1)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    assert!(wait_for(Duration::from_secs(120), || env.serving()));
    let refused = env.run(&["daemon", "status"]);
    let log =
        std::fs::read_to_string(env.data.path().join("data/logs/daemon.log")).unwrap_or_default();
    let _ = daemon.kill();
    let _ = daemon.wait();
    assert_eq!(refused.code(), 1, "{}\n{}", refused.stdout, refused.stderr);
    assert!(
        refused.stderr.contains("did not greet"),
        "nothing was said to it: {}",
        refused.stderr
    );
    assert!(log.contains("belongs to another user"), "{log}");
}

/// What a client says of a daemon that closed without a word: `unavailable`, `component:
/// "daemon"`, did not greet, nothing sent; never `not connected`, and no socket said to be
/// unusable.
#[cfg(unix)]
fn assert_did_not_greet(code: i32, stdout: &str) {
    assert_eq!(code, 1, "{stdout}");
    let document: Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(document["error"]["kind"], "unavailable", "{document}");
    assert_eq!(
        document["error"]["detail"]["component"], "daemon",
        "{document}"
    );
    let message = document["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("did not greet") && message.contains("nothing was sent"),
        "{message}"
    );
    assert!(
        !message.contains("not connected")
            && !message.contains("cannot be used")
            && !message.contains("credentials"),
        "{message}"
    );
}

/// REQ-SEC-016, external design §19.5 (handoff 018g-2; seen on `main` at `800d8d6`, macOS: the
/// client of a daemon that refused it said `reading the daemon's credentials failed (not
/// connected)`): **a daemon that refused and closed before the client reads its credentials is
/// "did not greet", on macOS as on Linux.** The client is made to look only once the daemon has
/// closed (the debug seam). (`mutation: ENOTCONN of the credentials read as before`, macOS)
#[cfg(unix)]
#[test]
fn req_sec_016_a_daemon_that_refused_and_closed_is_did_not_greet() {
    let env = Env::new();
    let _daemon = Spawned::start(
        &env,
        "refusing",
        &["daemon", "start", "--foreground"],
        &[(other_user().0, std::ffi::OsStr::new(&other_user().1))],
    );
    assert!(wait_for(Duration::from_secs(120), || env.serving()));
    let marker = env.data.path().join("connected");
    for _ in 0..5 {
        let refused = env.run_with(
            &["--json", "daemon", "status"],
            &[("MIMLYS_CONNECT_AWAITS_PEER", marker.to_str().unwrap())],
        );
        assert!(
            marker.exists(),
            "the client did not wait: {}",
            refused.stderr
        );
        std::fs::remove_file(&marker).unwrap();
        assert_did_not_greet(refused.code(), &refused.stdout);
        // The same words on Linux and macOS.
        assert!(
            refused.stdout.contains("end of stream"),
            "{}",
            refused.stdout
        );
    }
}

/// REQ-SEC-016, external design §19.5 (handoff 018g-2): **a daemon that ends before it accepts**
/// (its listener closed with the client waiting) is "did not greet" too, on Linux and macOS: the
/// two cannot be told apart on macOS, and nothing is sent in either. The test is the listener.
#[cfg(unix)]
#[test]
fn req_sec_016_a_daemon_that_closed_before_it_accepted_is_did_not_greet() {
    let env = Env::new();
    // The registry's directory and the data directory, as a daemon leaves them, then its socket.
    assert_eq!(env.run(&["daemon", "start"]).code(), 0);
    let socket = env.sockets()[0].clone();
    assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
    let marker = env.data.path().join("connected");
    let mut client = Spawned::start(
        &env,
        "client",
        &["--json", "daemon", "status"],
        &[("MIMLYS_CONNECT_AWAITS_PEER", marker.as_os_str())],
    );
    // The client is connected and waits; it was never accepted.
    client.wait_for_marker(&marker);
    drop(listener);
    let code = client.ended().unwrap();
    assert_did_not_greet(code, &client.stdout());
}

/// REQ-SEC-016, external design §19.5 (handoff 018g-2), the daemon's side: **a client that has
/// closed before the daemon looks at it is nothing to warn of**: the daemon goes on, and its log
/// does not say that credentials could not be read (macOS gives none of a closed peer).
#[cfg(unix)]
#[test]
fn req_sec_016_a_client_that_closed_at_once_is_not_warned_of() {
    let env = Env::new();
    assert_eq!(env.run(&["daemon", "start"]).code(), 0);
    let socket = env.sockets()[0].clone();
    for _ in 0..50 {
        drop(std::os::unix::net::UnixStream::connect(&socket).unwrap());
    }
    // Accepted in order: once this is answered, the daemon has looked at all of them.
    let log = PathBuf::from(env.status()["log"].as_str().unwrap());
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(
        !text.contains("could not be read") && !text.contains("not connected"),
        "{text}"
    );
}

/// REQ-SEC-016, THR-39: **the client sends nothing to a daemon of another user**: it reads the
/// daemon's credentials first, and a process that is not the user's own gets no hello.
#[test]
fn req_sec_016_the_client_refuses_a_daemon_of_another_user() {
    let env = Env::new();
    assert_eq!(env.run(&["daemon", "start"]).code(), 0);
    let refused = env.run_with(&["daemon", "status"], &[(other_user().0, &other_user().1)]);
    assert_eq!(refused.code(), 1, "{}\n{}", refused.stdout, refused.stderr);
    assert!(
        refused.stderr.contains("another account") && refused.stderr.contains("nothing was sent"),
        "{}",
        refused.stderr
    );
    // Handoff 018a-5: a refusal that mimlys makes on purpose, for safety, is `denied`
    // (`untrusted_peer`), and a restart does not change it: no `mimlys daemon restart` or `status`
    // in its words, in the text and in `--json`, on every platform.
    assert!(
        refused.stderr.starts_with("error (denied): ")
            && !refused.stderr.contains("daemon restart")
            && !refused.stderr.contains("daemon status"),
        "{}",
        refused.stderr
    );
    let json = env.run_with(
        &["--json", "daemon", "status"],
        &[(other_user().0, &other_user().1)],
    );
    assert_eq!(json.code(), 1, "{}\n{}", json.stdout, json.stderr);
    let document: Value = serde_json::from_str(json.stdout.trim()).unwrap();
    assert_eq!(document["error"]["kind"], "denied", "{document}");
    assert_eq!(
        document["error"]["detail"],
        serde_json::json!({ "reason": "untrusted_peer" }),
        "{document}"
    );
    let message = document["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("another account")
            && !message.contains("daemon restart")
            && !message.contains("daemon status"),
        "{message}"
    );
    // The same through a command that goes to the daemon for a request of its own: a daemon of
    // another account is no more used for a task than for its status.
    let task = env.run_with(
        &["--json", "task", "new", "--hold", "goal", "--scope", "."],
        &[(other_user().0, &other_user().1)],
    );
    assert_eq!(task.code(), 1, "{}\n{}", task.stdout, task.stderr);
    let document: Value = serde_json::from_str(task.stdout.trim()).unwrap();
    assert_eq!(document["error"]["kind"], "denied", "{document}");
    assert_eq!(
        document["error"]["detail"]["reason"], "untrusted_peer",
        "{document}"
    );
    // The daemon saw no hello from it: its log has no accepted client from that attempt.
    assert_eq!(env.status()["running"], true);
}

/// REQ-SEC-016: a socket path past the platform's limit is refused, saying why, and not truncated.
#[cfg(unix)]
#[test]
fn req_sec_016_a_socket_path_past_the_limit_is_refused() {
    let env = Env::new();
    let long = env.data.path().join("r".repeat(120));
    let mut cmd = env.command(&["daemon", "start"]);
    cmd.env("MIMLYS_RUN_DIR", &long);
    let refused = run_bounded(&mut cmd, env.data.path());
    assert_eq!(refused.code(), 1, "{}\n{}", refused.stdout, refused.stderr);
    assert!(
        refused.stderr.contains("past the") && refused.stderr.contains("never shortened"),
        "{}",
        refused.stderr
    );
    // Handoff 018a-5: the remedy is the person's (a shorter runtime directory), so it is
    // `invalid_request`, the kind its own process gave, and not `internal`: no "report it" tail.
    assert!(
        refused
            .stderr
            .starts_with("error (invalid_request): the daemon did not start: ")
            && !refused.stderr.contains("report it"),
        "{}",
        refused.stderr
    );
    let mut cmd = env.command(&["--json", "daemon", "start"]);
    cmd.env("MIMLYS_RUN_DIR", &long);
    let json = run_bounded(&mut cmd, env.data.path());
    assert_eq!(json.code(), 1, "{}\n{}", json.stdout, json.stderr);
    let document: Value = serde_json::from_str(json.stdout.trim()).unwrap();
    assert_eq!(document["error"]["kind"], "invalid_request", "{document}");
    assert_eq!(
        document["error"]["detail"],
        serde_json::json!({}),
        "{document}"
    );
}

/// ED §19.5 (014d): **a daemon that was killed leaves no pipe**, so there is nothing stale to remove
/// and nothing to say: the next command finds no daemon, goes on (the store's lock went with the
/// process), and `daemon status` says that none runs. (On Unix the same case leaves a socket,
/// which is removed and said once: the test above.)
#[cfg(windows)]
#[test]
fn req_cli_008_a_killed_daemon_leaves_no_pipe_and_the_next_command_goes_on() {
    let env = Env::new();
    let started = env.run(&["--json", "daemon", "start"]);
    let pid = serde_json::from_str::<Value>(started.stdout.trim()).unwrap()["daemon"]["pid"]
        .as_u64()
        .unwrap();
    let pid = u32::try_from(pid).unwrap();
    common::kill_pid(pid);
    assert!(wait_for(Duration::from_secs(30), || !common::pid_alive(
        pid
    )));
    let first = env.run(&["daemon", "status"]);
    assert_eq!(first.code(), 0, "{}\n{}", first.stdout, first.stderr);
    assert!(
        !first.stderr.contains("daemon not running"),
        "there is no stale pipe to say anything of: {}",
        first.stderr
    );
    assert_eq!(env.status()["running"], false);
    // Embedded again: the store is free, and a command that writes goes on.
    let scope = env.data.path().join("scope");
    std::fs::create_dir_all(&scope).unwrap();
    let ran = env.run(&["run", "goal", "--scope", scope.to_str().unwrap()]);
    assert_eq!(ran.code(), 0, "{}\n{}", ran.stdout, ran.stderr);
}
