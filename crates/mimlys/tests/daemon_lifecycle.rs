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
    /// and not only under the name it is bound as, `n-<hash>.sock`; on Windows, its record (made
    /// before it has its pipe) and the line of its log that says it serves.
    fn serving(&self) -> bool {
        let log = || {
            std::fs::read_to_string(self.data.path().join("data/logs/daemon.log"))
                .unwrap_or_default()
        };
        self.sockets().iter().any(|path| {
            if cfg!(windows) {
                log().contains("the daemon serves ")
            } else {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("d-"))
            }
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
    // A daemon that ends holds the store after it stops answering (handoff 018g-4), and `status`
    // says `running: true, answers: false` until it lets go: wait for the record to go, within the
    // bound, instead of reading it once at the moment the socket stops answering (handoff 018b-12,
    // item 5).
    assert!(
        wait_for(Duration::from_secs(60), || env.status()["running"] == false),
        "the daemon still holds the store: {}",
        env.status()
    );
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

/// External design §19.5 (handoff 018g-3, item 6): **a command that does not go on embedded does
/// not say that it does.** Of a dead daemon's socket, `--detach` (which needs a daemon) and a
/// command that starts one under `serve = "on_demand"` say `daemon not running` and no more; an
/// embedded command says that it runs embedded. (`mutation: runs embedded said under on_demand`;
/// `mutation: runs embedded said under --detach`; `mutation: runs embedded never said`)
#[cfg(unix)]
#[test]
fn req_cli_008_a_dead_daemons_socket_says_runs_embedded_only_for_a_command_that_does() {
    const EMBEDDED: &str =
        "daemon not running (it left its socket behind); this command runs embedded";
    const ALONE: &str = "daemon not running (it left its socket behind)";
    for (on_demand, detach) in [(false, false), (false, true), (true, false), (true, true)] {
        let env = Env::new();
        if on_demand {
            let config = std::fs::read_to_string(&env.config).unwrap();
            let config = config.replace("[runtime]\n", "[runtime]\nserve = \"on_demand\"\n");
            std::fs::write(&env.config, config).unwrap();
        }
        killed_daemon(&env);
        let scope = env.data.path().join("scope");
        std::fs::create_dir_all(&scope).unwrap();
        let mut args = vec!["run", "goal", "--scope", scope.to_str().unwrap()];
        if detach {
            args.push("--detach");
        }
        let out = env.run_with(&args, &[("MIMLYS_DAEMON_IDLE_MS", "60000")]);
        let said: Vec<&str> = out
            .stderr
            .lines()
            .filter(|line| line.contains("daemon not running"))
            .collect();
        let embedded = !on_demand && !detach;
        assert_eq!(
            said,
            vec![if embedded { EMBEDDED } else { ALONE }],
            "on_demand {on_demand}, --detach {detach}: {}\n{}",
            out.stdout,
            out.stderr
        );
    }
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
    // (`status` asserts that the command exits 0: nothing was refused.) The daemon holds the
    // store and does not answer yet: it is named as starting or ending (§19.5).
    let held = env.status();
    assert_eq!(held["running"], true, "{held}");
    assert_eq!(held["state"], "starting_or_ending", "{held}");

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
            status["running"] == true && status["answers"] != false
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

/// The wait for the store of a daemon that a test does not want to see give up by time (the
/// debug seam): longer than any wait of a test for it to end.
const WAITS_LONG: (&str, &str) = ("MIMLYS_DAEMON_LOCK_WAIT_MS", "600000");

/// A second daemon of the same store, in the foreground, that would wait [`WAITS_LONG`].
fn second_daemon(env: &Env) -> Spawned {
    Spawned::start(
        env,
        "beside",
        &["daemon", "start", "--foreground"],
        &[(WAITS_LONG.0, std::ffi::OsStr::new(WAITS_LONG.1))],
    )
}

/// REQ-CLI-008, external design §19.5 (handoff 018g-3, item 1): **a daemon that finds the store
/// held by a daemon ends at once,** naming it, and does not wait for the lock: it has ended while
/// the first still serves, so a stop of the first leaves none to take the store. The first one
/// recorded itself as soon as the store was its own, before it had its socket. (Held before its
/// socket's rename on Unix, so that the second is made then.) (`mutation: a daemon waits for a
/// store a daemon holds`; `mutation: the daemon recorded only once its socket is bound`)
#[test]
fn req_cli_008_a_daemon_beside_a_daemon_ends_at_once_naming_it() {
    let env = Env::new();
    #[cfg(unix)]
    let mut first = Held::start(&env);
    #[cfg(unix)]
    let first_pid = u64::from(first.child.id());
    #[cfg(windows)]
    let first_pid = first_daemon(&env);
    let mut second = second_daemon(&env);
    assert_eq!(second.ended(), Some(1), "{}", second.stderr());
    assert!(
        second.stderr().contains(&format!("pid {first_pid}")),
        "{}",
        second.stderr()
    );
    #[cfg(unix)]
    {
        // The second ended while the first had no socket yet: it was told by the record that the
        // first made when the store became its own, not by one made after the seam gave up.
        assert!(!env.serving(), "the first is still held: {}", first.said());
        first.release();
        assert!(
            wait_for(Duration::from_secs(60), || env.serving()),
            "{}",
            first.said()
        );
    }
    let stopped = env.run(&["daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    assert_eq!(store_lock(&env), mimlys_persist::LockState::Free);
    #[cfg(unix)]
    assert_eq!(first.ended(), Some(0), "{}", first.said());
}

/// External design §19.5 (item 1): **a store held by anything but a daemon is waited for:** a
/// runtime that records no daemon (an embedded command), and a lock with nothing recorded beside
/// it (a command that reads tests it so). The daemon is still there while the store is held, and
/// serves once it is released. (`mutation: a daemon gives up for any holder`)
#[test]
fn req_cli_008_a_daemon_waits_for_a_store_that_no_daemon_holds() {
    for recorded in [true, false] {
        let env = Env::new();
        let data = env.data.path().join("data");
        let runtime = recorded.then(|| common::holding::Holding::embedded(&data));
        let bare = (!recorded).then(|| {
            std::fs::create_dir_all(&data).unwrap();
            let lock = std::fs::File::create(data.join("mimlys.lock")).unwrap();
            lock.try_lock().unwrap();
            lock
        });
        let mut daemon = second_daemon(&env);
        // Nothing says that it has tried the lock: it is given time to, and a daemon that gives
        // up has then ended. A machine too slow for that passes the test, never fails it.
        std::thread::sleep(Duration::from_secs(3));
        assert!(
            daemon.child.try_wait().unwrap().is_none(),
            "it did not wait: {}",
            daemon.stderr()
        );
        drop((runtime, bare));
        assert!(
            wait_for(Duration::from_secs(60), || {
                let status = env.status();
                status["running"] == true && status["answers"] != false
            }),
            "{}",
            daemon.stderr()
        );
    }
}

/// External design §19.5 (item 3): **a `stop` that finds no daemon answering while a daemon holds
/// the store fails, naming it,** and never reports `running: false`; `restart` too, and it starts
/// nothing. (`mutation: no daemon answering reported as none running`)
#[test]
fn req_cli_008_stop_with_no_daemon_answering_fails_naming_the_daemon_that_holds_the_store() {
    let env = Env::new();
    let data = env.data.path().join("data");
    let holding = common::holding::Holding::daemon(&env.socket_dir(), &data);
    let me = std::process::id();
    for verb in ["stop", "restart"] {
        let out = env.run_with(
            &["--json", "daemon", verb],
            &[("MIMLYS_DAEMON_STOP_WAIT_MS", "1000")],
        );
        assert_eq!(out.code(), 1, "{}\n{}", out.stdout, out.stderr);
        let value: Value = serde_json::from_str(out.stdout.trim()).unwrap();
        assert_eq!(value["error"]["kind"], "unavailable", "{value}");
        assert_eq!(value["error"]["detail"]["component"], "daemon", "{value}");
        let message = value["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(&format!("still held by process {me}"))
                && message.contains("no daemon answered `stop`"),
            "{message}"
        );
        let mut expected = serde_json::json!({"paused": [], "queued": [], "holder_pid": me});
        if verb == "restart" {
            expected["restarted"] = false.into();
        }
        assert_eq!(value["daemon"], expected, "{value}");
    }
    drop(holding);
}

/// External design §19.5 (item 3): a store held by a command that runs embedded is no daemon's:
/// **`stop` says that no daemon runs, and names the command's process,** in text and in `--json`.
/// (`mutation: an embedded command's hold waited for as a daemon's`; `mutation: the holder not
/// named`)
#[test]
fn req_cli_008_stop_beside_an_embedded_command_says_no_daemon_runs_and_names_it() {
    let env = Env::new();
    let data = env.data.path().join("data");
    let holding = common::holding::Holding::embedded(&data);
    let me = std::process::id();
    // A stop that waited would fail at the end of this wait.
    let wait = [("MIMLYS_DAEMON_STOP_WAIT_MS", "1000")];
    let out = env.run_with(&["--json", "daemon", "stop"], &wait);
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(
        serde_json::from_str::<Value>(out.stdout.trim()).unwrap(),
        serde_json::json!({"daemon": {"running": false, "holder_pid": me}})
    );
    let out = env.run_with(&["daemon", "stop"], &wait);
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("no daemon is running")
            && out.stdout.contains(&format!("held by process {me}")),
        "{}",
        out.stdout
    );
    drop(holding);
    // With the store free, nothing is said of a holder.
    let out = env.run(&["--json", "daemon", "stop"]);
    assert_eq!(
        serde_json::from_str::<Value>(out.stdout.trim()).unwrap(),
        serde_json::json!({"daemon": {"running": false}})
    );
}

/// External design §19.5 (018f-4): **a `stop` (or `restart`) that cannot tell who holds the store
/// does not say that no daemon runs:** it fails, says what could not be told, and names what to
/// run. The lock cannot be tested, or the registry cannot be read (the debug seams), beside a
/// store that a registered daemon holds. (`mutation: Unknown acted on as Other again`;
/// `mutation: Unknown read as no daemon runs`)
fn req_cli_008_stop_that_cannot_tell_who_holds_the_store_does_not_say_no_daemon_runs_once() {
    for (seam, what) in [
        (
            "MIMLYS_PRETEND_LOCK_UNTESTED_MS",
            "the store's lock could not be tested",
        ),
        (
            "MIMLYS_PRETEND_REGISTRY_UNREAD_MS",
            "the registry of daemons could not be read",
        ),
    ] {
        let env = Env::new();
        let data = env.data.path().join("data");
        let holding = common::holding::Holding::daemon(&env.socket_dir(), &data);
        for verb in ["stop", "restart"] {
            // The look cannot tell for good, and the stop's own bound is shortened (018f-5: it
            // waits on what it cannot tell for that bound, not for the 200 ms of a confirmation).
            let begun = std::time::Instant::now();
            let out = env.run_with(
                &["--json", "daemon", verb],
                &[(seam, "600000"), ("MIMLYS_DAEMON_STOP_WAIT_MS", "1500")],
            );
            let said = format!("{}\n{}", out.stdout, out.stderr);
            assert!(
                begun.elapsed() >= Duration::from_millis(1500),
                "{seam} {verb}: it waited for its bound: {:?}",
                begun.elapsed()
            );
            assert_eq!(out.code(), 1, "{seam} {verb}: {said}");
            assert!(
                !said.contains("no daemon is running"),
                "{seam} {verb}: {said}"
            );
            assert!(
                said.contains(what) && said.contains("mimlys daemon status"),
                "{seam} {verb}: {said}"
            );
        }
        drop(holding);
    }
}

/// External design §19.5 (018f-5, item 4): **a `stop` waits on what it cannot tell before it says
/// so,** as on a daemon that holds the store without answering. The holder is one whose end takes
/// longer than a confirmation (200 ms), the case of 018f-4: the lock cannot be told for 1.5 s
/// (the debug seam), and the registered holder goes at 1 s; the stop, with its bound at 20 s, ends
/// with the store free, and says that no daemon runs. (`mutation: first_holder acts on Unknown at
/// CONFIRM`)
fn req_cli_008_stop_waits_on_a_holder_it_cannot_tell_and_finds_the_store_free_once() {
    for restart in [false, true] {
        let env = Env::new();
        let data = env.data.path().join("data");
        let holding = common::holding::Holding::daemon(&env.socket_dir(), &data);
        let verb = if restart { "restart" } else { "stop" };
        let envs = [
            ("MIMLYS_PRETEND_LOCK_UNTESTED_MS", "1500"),
            ("MIMLYS_DAEMON_STOP_WAIT_MS", "20000"),
        ];
        let out = std::thread::scope(|s| {
            let command = s.spawn(|| env.run_with(&["--json", "daemon", verb], &envs));
            std::thread::sleep(Duration::from_secs(1));
            drop(holding);
            command.join().unwrap()
        });
        let said = format!("{}\n{}", out.stdout, out.stderr);
        if restart {
            // A restart with no daemon starts one.
            assert_eq!(out.code(), 0, "{said}");
            assert!(!said.contains("could not be told"), "{said}");
        } else {
            assert_eq!(out.code(), 0, "{said}");
            assert_eq!(
                serde_json::from_str::<Value>(out.stdout.trim()).unwrap(),
                serde_json::json!({"daemon": {"running": false}}),
                "{said}"
            );
        }
    }
}

/// External design §19.5 (item 3): a `stop` that found no daemon answering waits while a daemon
/// holds the store; **one that releases it leaves none to stop,** and `restart` then starts one.
/// (The seam holds the command once it has seen the daemon's hold.)
#[test]
fn req_cli_008_stop_with_no_daemon_answering_succeeds_once_the_store_is_released() {
    for restart in [false, true] {
        let env = Env::new();
        let data = env.data.path().join("data");
        let holding = common::holding::Holding::daemon(&env.socket_dir(), &data);
        let verb = if restart { "restart" } else { "stop" };
        let (mut stop, held) = held_stop(&env, &["--json", "daemon", verb], None);
        drop(holding);
        release(&held);
        assert_eq!(
            stop.ended(),
            Some(0),
            "{}\n{}",
            stop.stdout(),
            stop.stderr()
        );
        let value: Value = serde_json::from_str(stop.stdout().trim()).unwrap();
        if restart {
            assert_eq!(value["daemon"]["running"], true, "{value}");
            assert_eq!(env.status()["running"], true);
        } else {
            assert_eq!(value, serde_json::json!({"daemon": {"running": false}}));
        }
    }
}

/// External design §19.5 (item 3): a daemon that held the store without its socket when `stop`
/// looked, and **comes to serve while the stop waits, is stopped,** and named as stopped. (Unix:
/// the hold before the socket's rename.)
#[cfg(unix)]
#[test]
fn req_cli_008_stop_stops_a_daemon_that_had_no_socket_yet_once_it_serves() {
    let env = Env::new();
    let mut daemon = Held::start(&env);
    let pid = u64::from(daemon.child.id());
    let (mut stop, held) = held_stop(&env, &["--json", "daemon", "stop"], None);
    daemon.release();
    assert!(
        wait_for(Duration::from_secs(60), || env.serving()),
        "{}",
        daemon.said()
    );
    release(&held);
    assert_eq!(
        stop.ended(),
        Some(0),
        "{}\n{}",
        stop.stdout(),
        stop.stderr()
    );
    assert_eq!(
        serde_json::from_str::<Value>(stop.stdout().trim()).unwrap(),
        serde_json::json!({"daemon": {"running": false, "pid": pid, "paused": [], "queued": []}})
    );
    assert_eq!(store_lock(&env), mimlys_persist::LockState::Free);
    assert_eq!(daemon.ended(), Some(0), "{}", daemon.said());
}

/// External design §19.5 (item 2): **a daemon that took the store and does not answer its `stop`
/// is waited for no longer than what is left of the one wait,** and the command fails then,
/// naming the holder, with what the first daemon paused. Here the second daemon is the test: it
/// holds the store, greets, reads the `stop` and says nothing. (Unix: the test makes the socket.)
/// (`mutation: a later daemon's answer waited for as long as the first's`)
#[cfg(unix)]
#[test]
fn req_cli_008_a_later_daemon_s_answer_is_waited_for_within_the_one_wait() {
    use mimlys::daemon::wire;
    use std::os::unix::net::UnixListener;
    let env = Env::new();
    let first = first_daemon(&env);
    let socket = env.sockets()[0].clone();
    let (mut stop, held) = held_stop(&env, &["--json", "daemon", "stop"], Some("5000"));
    let data = env.data.path().join("data");
    let holding = common::holding::Holding::daemon(&env.socket_dir(), &data);
    // The first daemon released the store, so its socket is gone.
    let listener = UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
    let (asked, was_asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        wire::write(
            &mut stream,
            &wire::DaemonHello {
                protocol: wire::PROTOCOL.to_owned(),
                hello_version: wire::HELLO_VERSION,
                runtime_version: env!("CARGO_PKG_VERSION").to_owned(),
                config_hash: String::new(),
                salt: wire::new_salt().unwrap(),
            },
        )
        .unwrap();
        let _: wire::ClientHello = wire::read(&mut stream).unwrap();
        wire::write(
            &mut stream,
            &wire::HelloAnswer {
                accepted: true,
                refusal: None,
                writes_refused: None,
            },
        )
        .unwrap();
        let request: wire::Request = wire::read(&mut stream).unwrap();
        let _ = asked.send(matches!(request, wire::Request::Stop));
        // The stream stays open, unanswered, until the process of the test ends.
        std::thread::sleep(Duration::from_secs(600));
        drop(stream);
    });
    release(&held);
    // Fails within the wait, long before the first daemon's own limit (LIM-O24).
    assert_still_held(&mut stop, first, u64::from(std::process::id()), false);
    assert_eq!(was_asked.recv_timeout(Duration::from_secs(1)), Ok(true));
    drop(holding);
}

/// A daemon of `env`, in the foreground, that exits for having nothing to do and stops at each
/// step of its end until the test lets it go (the debug seam). Dropped, it lets every step go.
struct Ending {
    dir: PathBuf,
    _daemon: Spawned,
}

impl Ending {
    const STEPS: [&'static str; 6] = [
        "refusing",
        "listening",
        "unlinked",
        "holding",
        "closed",
        "released",
    ];

    fn start(env: &Env) -> Self {
        let dir = env.data.path().join("at-the-end");
        std::fs::create_dir_all(&dir).unwrap();
        let daemon = Spawned::start(
            env,
            "ending",
            &["daemon", "start", "--foreground"],
            &[
                ("MIMLYS_DAEMON_HOLD_AT_THE_END", dir.as_os_str()),
                ("MIMLYS_DAEMON_IDLE_MS", std::ffi::OsStr::new("1000")),
            ],
        );
        Self {
            dir,
            _daemon: daemon,
        }
    }

    fn wait(&self, step: &str) {
        let marker = self.dir.join(step);
        assert!(
            wait_for(Duration::from_secs(120), || marker.exists()),
            "the daemon did not come to {step}"
        );
    }

    fn go(&self, step: &str) {
        std::fs::write(self.dir.join(format!("go-{step}")), "").unwrap();
    }

    fn go_all(&self) {
        for step in Self::STEPS {
            self.go(step);
        }
    }
}

impl Drop for Ending {
    fn drop(&mut self) {
        self.go_all();
    }
}

/// Returns once `command` has said that it waits for the daemon; it has not ended.
fn wait_until_it_waits(command: &mut Spawned) {
    wait_until_it_says(command, "waiting for it");
}

/// Returns once `command` has said `words` on standard error; it has not ended.
fn wait_until_it_says(command: &mut Spawned, words: &str) {
    let waiting = |c: &Spawned| c.stderr().contains(words);
    wait_for(Duration::from_secs(120), || {
        waiting(command) || command.child.try_wait().unwrap().is_some()
    });
    assert!(
        waiting(command) && command.child.try_wait().unwrap().is_none(),
        "it does not wait: {}\n{}",
        command.stdout(),
        command.stderr()
    );
}

/// `task new --hold`, a command that writes and that a daemon serves when one runs.
fn new_task(env: &Env) -> Vec<String> {
    let scope = env.data.path().join("scope");
    std::fs::create_dir_all(&scope).unwrap();
    [
        "--json",
        "task",
        "new",
        "--hold",
        "goal",
        "--scope",
        scope.to_str().unwrap(),
    ]
    .map(str::to_owned)
    .to_vec()
}

fn started_new_task(env: &Env, envs: &[(&str, &std::ffi::OsStr)]) -> Spawned {
    let args = new_task(env);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    Spawned::start(env, "client", &args, envs)
}

/// The command ended in success and made its task, once.
fn assert_made_one_task(env: &Env, command: &mut Spawned) {
    assert_eq!(
        command.ended(),
        Some(0),
        "{}\n{}",
        command.stdout(),
        command.stderr()
    );
    let tasks = env.run(&["--json", "task", "list"]);
    let tasks: Value = serde_json::from_str(tasks.stdout.trim()).unwrap();
    assert_eq!(tasks.as_array().unwrap().len(), 1, "{tasks}");
}

/// External design §19.5, "A daemon met while it ends" (handoff 018g-3, item 5; the event measured
/// on `main`: `greeted, refused Stopping`): **a command that a daemon refuses because it is ending
/// waits for it and runs embedded;** nothing of its request was sent, and its task is made once.
/// The daemon has decided to exit for idleness and still accepts. (`mutation: an ending daemon
/// fails the command`; `mutation: the daemon takes requests after it has decided to exit`)
#[test]
fn ed_19_5_a_command_refused_by_an_ending_daemon_waits_and_runs_embedded() {
    let env = Env::new();
    let ending = Ending::start(&env);
    ending.wait("refusing");
    let mut command = started_new_task(&env, &[]);
    wait_until_it_waits(&mut command);
    ending.go_all();
    assert_made_one_task(&env, &mut command);
}

/// External design §19.5 (handoff 018g-3, item 5; measured: `no socket`, the store's lock held):
/// **a command that finds no daemon while the one that ended still holds the store waits for the
/// store** and runs embedded. (`mutation: a daemon that holds the store with no socket is not
/// waited for`)
#[test]
fn ed_19_5_a_command_beside_a_daemon_that_has_closed_and_not_released_waits() {
    let env = Env::new();
    let ending = Ending::start(&env);
    for step in ["refusing", "listening", "unlinked"] {
        ending.go(step);
    }
    ending.wait("holding");
    let mut command = started_new_task(&env, &[]);
    wait_until_it_waits(&mut command);
    ending.go_all();
    assert_made_one_task(&env, &mut command);
}

/// External design §19.5 (018f-5, item 3): **a command that finds no daemon, and cannot tell who
/// holds the store, waits as for a daemon,** and runs embedded once the store is free. The daemon
/// has closed and not released; the command's look at the holder cannot tell for 6 s (the debug
/// seam), and the daemon releases the store at once. A command that read "cannot tell" as "no
/// daemon" would not wait. (`mutation: waits takes Unknown for no daemon`)
fn ed_19_5_a_command_beside_an_ending_daemon_waits_while_it_cannot_tell_who_holds_once() {
    let env = Env::new();
    let ending = Ending::start(&env);
    for step in ["refusing", "listening", "unlinked"] {
        ending.go(step);
    }
    ending.wait("holding");
    let seam = std::ffi::OsStr::new("6000");
    let mut command = started_new_task(&env, &[("MIMLYS_PRETEND_LOCK_UNTESTED_MS", seam)]);
    wait_until_it_waits(&mut command);
    // The daemon is gone, and the store is free; what the command's look says is not yet told.
    ending.go_all();
    std::thread::sleep(Duration::from_millis(1000));
    assert!(
        command.child.try_wait().unwrap().is_none(),
        "it waited while it could not tell: {}\n{}",
        command.stdout(),
        command.stderr()
    );
    assert_made_one_task(&env, &mut command);
}

/// External design §19.5 (handoff 018g-3, item 5; measured: `did not greet`, the connection ended
/// or reset): **a client that a daemon's end dropped without a word is not told that it did not
/// greet.** The client connects once the daemon accepts no more, and the daemon removes its socket
/// **before** it closes the listener that drops the client; the client finds the socket gone,
/// waits for the store and runs embedded. (Unix: a socket is a file.) (`mutation: a daemon met
/// while it ends read as did not greet`; `mutation: the listener closed before the socket is
/// removed`)
#[cfg(unix)]
#[test]
fn ed_19_5_a_client_dropped_by_a_daemons_end_waits_and_runs_embedded() {
    let env = Env::new();
    let ending = Ending::start(&env);
    ending.go("refusing");
    ending.wait("listening");
    let connected = env.data.path().join("connected");
    let mut command = started_new_task(
        &env,
        &[("MIMLYS_CONNECT_AWAITS_PEER", connected.as_os_str())],
    );
    command.wait_for_marker(&connected);
    ending.go("listening");
    ending.wait("unlinked");
    assert!(env.sockets().is_empty(), "the socket goes first");
    assert!(
        command.child.try_wait().unwrap().is_none() && command.stderr().is_empty(),
        "the listener is still open: {}",
        command.stderr()
    );
    ending.go("unlinked");
    ending.wait("holding");
    wait_until_it_waits(&mut command);
    ending.go_all();
    assert_made_one_task(&env, &mut command);
}

/// External design §19.5 (handoff 018g-3, item 5): **under `serve = "on_demand"` a command that
/// meets an ending daemon starts another** once the store is free, and goes through it.
/// (`mutation: an ending daemon fails a command under on_demand`)
#[test]
fn ed_19_5_under_on_demand_a_command_that_meets_an_ending_daemon_starts_another() {
    let env = Env::new();
    let config = std::fs::read_to_string(&env.config).unwrap();
    let config = config.replace("[runtime]\n", "[runtime]\nserve = \"on_demand\"\n");
    std::fs::write(&env.config, config).unwrap();
    let ending = Ending::start(&env);
    ending.wait("refusing");
    let mut command = started_new_task(&env, &[]);
    // It says so after LIM-O14 of finding the store held and no daemon that serves.
    wait_until_it_says(&mut command, "waiting for the store");
    ending.go_all();
    assert_made_one_task(&env, &mut command);
    assert!(
        command.stderr().contains("started a daemon"),
        "{}",
        command.stderr()
    );
}

/// External design §19.5 (handoff 018g-3, item 5): **a look that fails while an ending daemon is
/// waited out is not the command's failure,** under `manual` and under `on_demand`. The daemon
/// refuses the command as it exits, then accepts no more with its socket still there (the debug
/// seam), so that the command's next look is not greeted. It stays so for longer than a look
/// waits for a hello (LIM-O14), so that at least one fails; the command goes on all the same.
/// (`mutation: a failed look is the answer`; `mutation: on_demand does not know it met an ending
/// daemon`)
#[cfg(unix)]
#[test]
fn ed_19_5_a_look_that_is_not_greeted_while_an_ending_daemon_is_waited_out_is_no_failure() {
    for on_demand in [false, true] {
        let env = Env::new();
        if on_demand {
            let config = std::fs::read_to_string(&env.config).unwrap();
            let config = config.replace("[runtime]\n", "[runtime]\nserve = \"on_demand\"\n");
            std::fs::write(&env.config, config).unwrap();
        }
        let ending = Ending::start(&env);
        ending.wait("refusing");
        let mut command = started_new_task(&env, &[]);
        wait_until_it_says(
            &mut command,
            if on_demand {
                "waiting for the store"
            } else {
                "waiting for it"
            },
        );
        ending.go("refusing");
        ending.wait("listening");
        std::thread::sleep(Duration::from_millis(
            3 * mimlys_core::limits::LIM_O14_DAEMON_CONNECT_MS,
        ));
        ending.go_all();
        assert_made_one_task(&env, &mut command);
    }
}

/// External design §19.5 (handoff 018g-3, item 5): **`daemon start` that meets an ending daemon
/// starts another** once the store is free: the ending one is not "already running", and its
/// refusal is not the command's. The process that the start made has ended, having lost the store
/// to the ending daemon (the debug seam), before that one is let go.
/// (`mutation: daemon start refused by an ending daemon`)
#[test]
fn ed_19_5_daemon_start_beside_an_ending_daemon_starts_another() {
    let env = Env::new();
    let ending = Ending::start(&env);
    ending.wait("refusing");
    let at_the_store = env.data.path().join("at-the-store");
    std::fs::create_dir_all(&at_the_store).unwrap();
    std::fs::write(at_the_store.join("go-before"), "").unwrap();
    let mut start = Spawned::start(
        &env,
        "start",
        &["daemon", "start"],
        &[("MIMLYS_DAEMON_HOLD_AT_THE_STORE", at_the_store.as_os_str())],
    );
    start.wait_for_marker(&at_the_store.join("gave-up"));
    std::fs::write(at_the_store.join("go-gave-up"), "").unwrap();
    ending.go_all();
    assert_eq!(
        start.ended(),
        Some(0),
        "{}\n{}",
        start.stdout(),
        start.stderr()
    );
    assert_eq!(env.status()["running"], true);
}

/// REQ-CLI-008, external design §19.5: **a `daemon start` whose own process another daemon is
/// ahead of says "already running",** naming that daemon: it did not start the one that serves.
/// The process it made is held before it tries the store (the debug seam) while another start
/// succeeds. (`mutation: a start that lost says it started`)
#[test]
fn req_cli_008_a_start_that_another_daemon_is_ahead_of_says_already_running() {
    let env = Env::new();
    let at_the_store = env.data.path().join("at-the-store");
    std::fs::create_dir_all(&at_the_store).unwrap();
    let mut start = Spawned::start(
        &env,
        "start",
        &["--json", "daemon", "start"],
        &[("MIMLYS_DAEMON_HOLD_AT_THE_STORE", at_the_store.as_os_str())],
    );
    start.wait_for_marker(&at_the_store.join("before"));
    let other = env.run(&["--json", "daemon", "start"]);
    assert_eq!(other.code(), 0, "{}\n{}", other.stdout, other.stderr);
    let other: Value = serde_json::from_str(other.stdout.trim()).unwrap();
    assert_eq!(start.ended(), Some(0), "{}", start.stderr());
    // The held process goes on, finds a daemon holding the store, and ends.
    std::fs::write(at_the_store.join("go-gave-up"), "").unwrap();
    std::fs::write(at_the_store.join("go-before"), "").unwrap();
    let value: Value = serde_json::from_str(start.stdout().trim()).unwrap();
    assert_eq!(value["daemon"]["already_running"], true, "{value}");
    assert_eq!(value["daemon"]["pid"], other["daemon"]["pid"], "{value}");
}

/// `daemon status` and `status` beside a daemon that holds the store and does not answer:
/// `daemon status` returns within one look (LIM-O14) and a second, waiting for nothing; both name
/// it, as starting or ending, with `pid`, in text and in `--json`.
fn assert_reports_a_daemon_that_does_not_answer(env: &Env, pid: u32) {
    let one_look = Duration::from_millis(mimlys_core::limits::LIM_O14_DAEMON_CONNECT_MS + 1_000);
    let json = |out: &common::Bounded| -> Value {
        assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
        serde_json::from_str(out.stdout.trim()).unwrap()
    };
    let started = std::time::Instant::now();
    let out = env.run(&["--json", "daemon", "status"]);
    let took = started.elapsed();
    assert!(took <= one_look, "{took:?}\n{}", out.stderr);
    assert!(!out.stderr.contains("waiting for it"), "{}", out.stderr);
    let daemon = json(&out)["daemon"].clone();
    assert_eq!(daemon["running"], true, "{daemon}");
    assert_eq!(daemon["answers"], false, "{daemon}");
    assert_eq!(daemon["state"], "starting_or_ending", "{daemon}");
    assert_eq!(daemon["pid"], pid, "{daemon}");
    let text = env.run(&["daemon", "status"]);
    assert_eq!(text.code(), 0, "{}", text.stderr);
    for words in [
        format!("a daemon (pid {pid}) holds "),
        "does not answer: it is starting or ending".to_owned(),
    ] {
        assert!(text.stdout.contains(&words), "{words}: {}", text.stdout);
    }
    let status = json(&env.run(&["--json", "status"]));
    assert_eq!(status["mode"], "served", "{status}");
    assert_eq!(status["daemon"]["pid"], pid, "{status}");
    assert_eq!(status["daemon"]["answers"], false, "{status}");
    let status = env.run(&["status"]);
    let line = format!("mode: served by a daemon (pid {pid}) that does not answer");
    assert!(status.stdout.contains(&line), "{}", status.stdout);
}

/// External design §19.5, "What reports, never waits" (handoff 018g-4, item 3): **a daemon that
/// is ending is reported, not waited for,** whether it still refuses a hello or has its socket
/// gone. It is held there until the test lets it go, so a report that waited would not return in
/// time. (`mutation: daemon status waits as before`; `mutation: an ending daemon refused`)
#[test]
fn ed_19_5_daemon_status_does_not_wait_for_an_ending_daemon() {
    let env = Env::new();
    let ending = Ending::start(&env);
    ending.wait("refusing");
    let pid: u32 = std::fs::read_to_string(ending.dir.join("refusing"))
        .unwrap()
        .parse()
        .unwrap();
    assert_reports_a_daemon_that_does_not_answer(&env, pid);
    for step in ["refusing", "listening", "unlinked"] {
        ending.go(step);
    }
    ending.wait("holding");
    assert_reports_a_daemon_that_does_not_answer(&env, pid);
}

/// External design §19.5 (handoff 018g-4, item 3): **a daemon held at the store that answers
/// nothing** is reported so. The test holds the store as a daemon, with nothing at its address.
/// (`mutation: a silent daemon reported as none`)
#[test]
fn ed_19_5_daemon_status_names_a_holder_with_nothing_at_its_address() {
    let env = Env::new();
    // The registry's directory and the data directory, as a daemon leaves them.
    first_daemon(&env);
    assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
    let data = env.data.path().join("data");
    let _holding = common::holding::Holding::daemon(&env.socket_dir(), &data);
    assert_reports_a_daemon_that_does_not_answer(&env, std::process::id());
}

/// External design §19.5 (handoff 018g-4, item 3): **a daemon that takes a connection and never
/// greets** costs a report one look, no more: here the test holds the store and a socket at the
/// daemon's address that accepts nothing. (Unix: the test makes the socket.) (`mutation: a
/// greeting not answered in time is the report's error`)
#[cfg(unix)]
#[test]
fn ed_19_5_daemon_status_waits_one_look_for_a_daemon_that_never_greets() {
    use std::os::unix::net::UnixListener;
    let env = Env::new();
    first_daemon(&env);
    let socket = env.sockets()[0].clone();
    assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
    let data = env.data.path().join("data");
    let _holding = common::holding::Holding::daemon(&env.socket_dir(), &data);
    let _listener = UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_reports_a_daemon_that_does_not_answer(&env, std::process::id());
}

/// External design §19.5 (handoff 018g-3, item 5): **`daemon stop` that meets a daemon that is
/// ending for idleness stops it,** and says so with the store free.
#[test]
fn ed_19_5_daemon_stop_stops_an_ending_daemon() {
    let env = Env::new();
    let ending = Ending::start(&env);
    ending.wait("refusing");
    let (mut stop, held) = held_stop(&env, &["--json", "daemon", "stop"], None);
    ending.go_all();
    release(&held);
    assert_eq!(
        stop.ended(),
        Some(0),
        "{}\n{}",
        stop.stdout(),
        stop.stderr()
    );
    let value: Value = serde_json::from_str(stop.stdout().trim()).unwrap();
    assert_eq!(value["daemon"]["running"], false, "{value}");
    assert_eq!(store_lock(&env), mimlys_persist::LockState::Free);
}

/// External design §19.5 (handoff 018g-3, item 5): **an ending daemon that ends before it answers
/// `stop` is no failure of the command:** `stop` may be asked again, and there is nothing left to
/// ask. Here the ending daemon is the test: it holds the store, refuses as ending, reads the
/// `stop` and goes. (Unix: the test makes the socket.) (`mutation: a stop unanswered by an ending
/// daemon fails`)
#[cfg(unix)]
#[test]
fn ed_19_5_a_stop_that_an_ending_daemon_never_answers_is_no_failure() {
    let (out, asked) =
        stop_that_is_never_answered(Some(mimlys::daemon::wire::RefusalKind::Stopping));
    assert!(asked, "it was asked to stop");
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    let value: Value = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(value["daemon"]["running"], false, "{value}");
}

/// External design §19.5: **a daemon that was not ending and ends a `stop` without answering it
/// fails the command,** as before 018g-3: what it paused is not known.
/// (`mutation: any unanswered stop is no failure`)
#[cfg(unix)]
#[test]
fn req_cli_008_a_stop_that_a_serving_daemon_never_answers_fails() {
    let (out, asked) = stop_that_is_never_answered(None);
    assert!(asked, "it was asked to stop");
    assert_eq!(out.code(), 1, "{}\n{}", out.stdout, out.stderr);
    let value: Value = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(value["error"]["detail"]["component"], "daemon", "{value}");
}

/// `daemon stop --json` against a daemon that is the test: it holds the store, accepts the client
/// or refuses it with `refused`, reads the `stop` and goes without a word. With it, whether `stop`
/// was what it read.
#[cfg(unix)]
fn stop_that_is_never_answered(
    refused: Option<mimlys::daemon::wire::RefusalKind>,
) -> (common::Bounded, bool) {
    use mimlys::daemon::wire;
    use std::os::unix::net::UnixListener;
    let env = Env::new();
    // The registry's directory and the data directory, as a daemon leaves them, then its socket.
    first_daemon(&env);
    let socket = env.sockets()[0].clone();
    assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
    let data = env.data.path().join("data");
    let holding = common::holding::Holding::daemon(&env.socket_dir(), &data);
    let listener = UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
    let daemon = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        wire::write(
            &mut stream,
            &wire::DaemonHello {
                protocol: wire::PROTOCOL.to_owned(),
                hello_version: wire::HELLO_VERSION,
                runtime_version: env!("CARGO_PKG_VERSION").to_owned(),
                config_hash: String::new(),
                salt: wire::new_salt().unwrap(),
            },
        )
        .unwrap();
        let _: wire::ClientHello = wire::read(&mut stream).unwrap();
        wire::write(
            &mut stream,
            &wire::HelloAnswer {
                accepted: refused.is_none(),
                refusal: refused.map(|kind| wire::Refusal {
                    kind,
                    message: "the daemon is stopping".to_owned(),
                    reference: None,
                }),
                writes_refused: None,
            },
        )
        .unwrap();
        let request: wire::Request = wire::read(&mut stream).unwrap();
        std::fs::remove_file(&socket).unwrap();
        drop(listener);
        drop(holding);
        drop(stream);
        matches!(request, wire::Request::Stop)
    });
    let out = env.run(&["--json", "daemon", "stop"]);
    (out, daemon.join().unwrap())
}

/// External design §19.5 (handoff 018g-3, item 5): **the wait for a daemon that is met while it
/// ends is bounded** (as a stop's, here shortened by the debug seam): one that does not go is then
/// said as what it is, its own refusal; a daemon that holds the store and never answers leaves the
/// command to the store's refusal. The line that says it waits is said once. (`mutation: the wait
/// has no bound`; `mutation: the waiting line at every look`)
#[test]
fn ed_19_5_the_wait_for_a_daemon_that_does_not_go_is_bounded() {
    let env = Env::new();
    let wait = [("MIMLYS_DAEMON_STOP_WAIT_MS", std::ffi::OsStr::new("1000"))];
    let said_once = |command: &Spawned| command.stderr().matches("waiting for it").count();
    {
        let ending = Ending::start(&env);
        ending.wait("refusing");
        let mut command = started_new_task(&env, &wait);
        assert_eq!(command.ended(), Some(1), "{}", command.stdout());
        let value: Value = serde_json::from_str(command.stdout().trim()).unwrap();
        assert_eq!(value["error"]["detail"]["component"], "daemon", "{value}");
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("stopping"),
            "{value}"
        );
        assert_eq!(said_once(&command), 1, "{}", command.stderr());
        ending.go_all();
        assert!(wait_for(Duration::from_secs(60), || store_lock(&env)
            == mimlys_persist::LockState::Free));
    }
    let _holding =
        common::holding::Holding::daemon(&env.socket_dir(), &env.data.path().join("data"));
    let mut command = started_new_task(&env, &wait);
    assert_eq!(command.ended(), Some(1), "{}", command.stdout());
    let value: Value = serde_json::from_str(command.stdout().trim()).unwrap();
    assert_eq!(value["error"]["kind"], "conflict", "{value}");
    assert_eq!(
        value["error"]["detail"]["holder_pid"],
        std::process::id(),
        "{value}"
    );
    assert_eq!(said_once(&command), 1, "{}", command.stderr());
}

/// The process ids of the daemons recorded as living.
fn recorded_daemons(env: &Env) -> Vec<u32> {
    mimlys::registry::Registry::new(
        env.registry.path(),
        mimlys::registry::Bounds::default(),
        std::sync::Arc::new(mimlys_core::clock::SystemClock),
    )
    .daemons()
    .unwrap()
    .iter()
    .map(|d| d.pid)
    .collect()
}

/// External design §19.5 (handoff 018g-4, item 2): **the store goes first, and the record last.**
/// With the app closed and the store still the daemon's, a second daemon names it and exits: it
/// does not wait for the lock, which it would for a holder that is no daemon. Then the store is
/// free, while the daemon lives and its record is there; then the record goes. (`mutation: the
/// record dropped before the store`; `mutation: the store released by the process's end alone`)
#[test]
fn ed_19_5_the_record_outlasts_the_stores_lock() {
    let env = Env::new();
    let data = env.data.path().join("data");
    let ending = Ending::start(&env);
    for step in ["refusing", "listening", "unlinked", "holding"] {
        ending.go(step);
    }
    ending.wait("closed");
    let first: u32 = std::fs::read_to_string(ending.dir.join("closed"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(matches!(
        store_lock(&env),
        mimlys_persist::LockState::Held(_)
    ));
    let mut second = second_daemon(&env);
    assert_eq!(second.ended(), Some(1), "{}", second.stderr());
    assert!(
        second.stderr().contains(&format!("pid {first}")),
        "{}",
        second.stderr()
    );
    ending.go("closed");
    ending.wait("released");
    assert_eq!(store_lock(&env), mimlys_persist::LockState::Free);
    assert_eq!(recorded_daemons(&env), vec![first], "the record goes last");
    // Another process takes the store while this one still lives.
    drop(mimlys_persist::sqlite::open(&data).unwrap());
    ending.go("released");
    assert!(wait_for(Duration::from_secs(60), || recorded_daemons(&env)
        .is_empty()));
}

/// A daemon of `env` that serves, in the foreground, for the test to stop: held at each step of
/// its end, and before it answers a control request (the directory returned, a file there named
/// for the request).
fn held_daemon(env: &Env, answer_wait_ms: &str) -> (Ending, PathBuf) {
    let dir = env.data.path().join("at-the-end");
    let answering = env.data.path().join("answering");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&answering).unwrap();
    let daemon = Spawned::start(
        env,
        "held",
        &["daemon", "start", "--foreground"],
        &[
            ("MIMLYS_DAEMON_HOLD_AT_THE_END", dir.as_os_str()),
            ("MIMLYS_DAEMON_HOLD_THE_ANSWER", answering.as_os_str()),
            (
                "MIMLYS_DAEMON_ANSWER_WAIT_MS",
                std::ffi::OsStr::new(answer_wait_ms),
            ),
        ],
    );
    assert!(wait_for(Duration::from_secs(120), || env.serving()));
    (
        Ending {
            dir,
            _daemon: daemon,
        },
        answering,
    )
}

/// External design §19.5 (handoff 018g-4): **a daemon that is stopped answers what it had taken
/// before it gives the store up.** A `task new` that the daemon has applied and not answered is
/// answered although `daemon stop` came meanwhile: the command succeeds and its task is there once.
/// (`mutation: the daemon does not wait for the requests it handles`; `mutation: a request not
/// counted`)
#[test]
fn ed_19_5_a_request_taken_before_the_stop_is_answered() {
    let env = Env::new();
    let (ending, answering) = held_daemon(&env, "60000");
    let mut command = started_new_task(&env, &[]);
    command.wait_for_marker(&answering.join("create_task"));
    let mut stop = Spawned::start(&env, "stop", &["daemon", "stop"], &[]);
    for step in ["listening", "unlinked"] {
        ending.go(step);
    }
    ending.wait("holding");
    ending.go("holding");
    // A daemon that does not wait is at its next step at once; one that waits is not, however
    // long this looks.
    assert!(
        !wait_for(Duration::from_secs(2), || ending
            .dir
            .join("closed")
            .exists()),
        "it went on with a request unanswered"
    );
    std::fs::write(answering.join("go-create_task"), "").unwrap();
    assert_made_one_task(&env, &mut command);
    ending.go_all();
    assert_eq!(stop.ended(), Some(0), "{}", stop.stderr());
}

/// External design §19.5 (handoff 018g-4): **the wait for what was taken is bounded** (LIM-O1,
/// shortened by the debug seam). A daemon whose request does not finish ends without releasing the
/// store itself: its process's end releases the store, and the record is not taken away first.
/// (`mutation: the wait for requests has no bound`; `mutation: the store released under a
/// request`; `mutation: the record taken away though the store was not released`)
#[test]
fn ed_19_5_a_request_that_does_not_finish_leaves_the_store_to_the_processs_end() {
    let env = Env::new();
    let (ending, answering) = held_daemon(&env, "200");
    let mut command = started_new_task(&env, &[]);
    command.wait_for_marker(&answering.join("create_task"));
    let mut stop = Spawned::start(&env, "stop", &["daemon", "stop"], &[]);
    for step in ["listening", "unlinked", "holding"] {
        ending.go(step);
    }
    ending.wait("closed");
    ending.go("closed");
    // The daemon keeps both, and says so by its record, until its process ends.
    ending.wait("kept");
    assert_ne!(store_lock(&env), mimlys_persist::LockState::Free);
    assert_eq!(recorded_daemons(&env), [ending._daemon.child.id()]);
    ending.go("kept");
    assert_eq!(stop.ended(), Some(0), "{}", stop.stderr());
    assert!(
        !ending.dir.join("released").exists(),
        "the store was not released under a request"
    );
    assert_eq!(store_lock(&env), mimlys_persist::LockState::Free);
    assert!(recorded_daemons(&env).is_empty());
    assert_eq!(command.ended(), Some(1), "{}", command.stdout());
    let log = std::fs::read_to_string(env.data.path().join("data/logs/daemon.log")).unwrap();
    assert!(log.contains("a request is still being handled"), "{log}");
}

/// The client's seam at its request (handoff 018g-4, item 4): the directory it holds in.
struct AtTheRequest(PathBuf);

impl AtTheRequest {
    fn new(env: &Env) -> Self {
        let dir = env.data.path().join("at-the-request");
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// `task new --hold`, held where the test does not let it go.
    fn new_task(&self, env: &Env) -> Spawned {
        started_new_task(
            env,
            &[("MIMLYS_CLIENT_HOLD_AT_THE_REQUEST", self.0.as_os_str())],
        )
    }

    fn go(&self, steps: &[&str]) {
        for step in steps {
            std::fs::write(self.0.join(format!("go-{step}")), "").unwrap();
        }
    }

    fn wait(&self, command: &mut Spawned, step: &str) {
        command.wait_for_marker(&self.0.join(step));
    }
}

fn serve_on_demand(env: &Env) {
    let config = std::fs::read_to_string(&env.config).unwrap();
    let config = config.replace("[runtime]\n", "[runtime]\nserve = \"on_demand\"\n");
    std::fs::write(&env.config, config).unwrap();
}

/// A daemon of `env` in the foreground, a child of the test, serving: what has ended of it is
/// known to the test.
fn foreground_daemon(env: &Env, envs: &[(&str, &std::ffi::OsStr)]) -> Spawned {
    let daemon = Spawned::start(env, "daemon", &["daemon", "start", "--foreground"], envs);
    assert!(wait_for(Duration::from_secs(120), || env.serving()));
    daemon
}

fn task_count(env: &Env) -> usize {
    let tasks = env.run(&["--json", "task", "list"]);
    let tasks: Value = serde_json::from_str(tasks.stdout.trim()).unwrap();
    tasks.as_array().unwrap().len()
}

/// The command failed `unavailable`, `component: "daemon"`, with `reason`; returns its message.
fn assert_lost(command: &mut Spawned, reason: &str) -> String {
    assert_eq!(
        command.ended(),
        Some(1),
        "{}\n{}",
        command.stdout(),
        command.stderr()
    );
    let value: Value = serde_json::from_str(command.stdout().trim()).unwrap();
    assert_eq!(value["error"]["kind"], "unavailable", "{value}");
    assert_eq!(value["error"]["detail"]["component"], "daemon", "{value}");
    assert_eq!(value["error"]["detail"]["reason"], reason, "{value}");
    value["error"]["message"].as_str().unwrap().to_owned()
}

/// External design §19.5, "What a command says when the daemon goes away under it" (handoff
/// 018g-4, item 4): **a command whose request was not sent runs as it would have with no
/// daemon:** embedded under `manual`, and with a daemon started under `on_demand`. The daemon
/// has greeted it, and ends before it writes its request. Its task is made once. (`mutation: a
/// request not sent fails under manual`; `mutation: the refused write reported as a lost answer`)
#[test]
fn ed_19_5_a_request_not_sent_runs_as_with_no_daemon() {
    for on_demand in [false, true] {
        let env = Env::new();
        if on_demand {
            serve_on_demand(&env);
        }
        let mut daemon = foreground_daemon(&env, &[]);
        let at = AtTheRequest::new(&env);
        // The daemon that the second run starts is not held.
        at.go(&["spawned"]);
        let mut command = at.new_task(&env);
        at.wait(&mut command, "before-create_task");
        assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
        assert_eq!(daemon.ended(), Some(0), "{}", daemon.stderr());
        at.go(&["before-create_task", "after-create_task"]);
        assert_made_one_task(&env, &mut command);
        assert_eq!(env.status()["running"], on_demand, "{}", command.stderr());
        if on_demand {
            assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
        }
    }
}

/// External design §19.5 (item 4): **a daemon that `on_demand` started for a command and that is
/// gone before it greeted** (a `daemon stop` in progress) leaves the command `not_sent`: nothing
/// was done, and it can be run again. (`mutation: a started daemon that ended is one that did not
/// start`)
#[test]
fn ed_19_5_a_started_daemon_gone_before_it_greeted_is_not_sent() {
    let env = Env::new();
    serve_on_demand(&env);
    let at = AtTheRequest::new(&env);
    let mut command = at.new_task(&env);
    at.wait(&mut command, "spawned");
    assert!(wait_for(Duration::from_secs(120), || env.serving()));
    assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
    at.go(&["spawned", "before-create_task", "after-create_task"]);
    let message = assert_lost(&mut command, "not_sent");
    assert!(
        message.contains("ended before it could be used") && message.contains("nothing was done"),
        "{message}"
    );
    assert_eq!(task_count(&env), 0);
    assert_eq!(env.status()["running"], false);
}

/// Returns once the process `pid`, a child of a process that does not reap it here, has ended: it
/// has no status or is a zombie, and holds nothing open.
#[cfg(unix)]
fn wait_until_exited(pid: u64) {
    let ended = || {
        let out = Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        let stat = String::from_utf8_lossy(&out.stdout);
        stat.trim().is_empty() || stat.trim().starts_with('Z')
    };
    assert!(wait_for(Duration::from_secs(60), ended), "{pid} runs");
}

/// External design §19.5 (item 4): **a command that started its daemon, was greeted by it, and
/// finds it gone before it sends is not run again with another:** under `on_demand` that is a
/// `daemon stop` in progress, and it fails `not_sent`. (Unix: the test looks for the process's
/// end.) (`mutation: a command whose own daemon went away run again`; `mutation: what the command
/// started is not noted`)
#[cfg(unix)]
#[test]
fn ed_19_5_a_request_not_sent_to_the_daemon_the_command_started_is_not_run_again() {
    let env = Env::new();
    serve_on_demand(&env);
    let at = AtTheRequest::new(&env);
    at.go(&["spawned"]);
    let mut command = at.new_task(&env);
    at.wait(&mut command, "before-create_task");
    let pid = env.status()["pid"].as_u64().unwrap();
    assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
    wait_until_exited(pid);
    at.go(&["before-create_task", "after-create_task"]);
    let message = assert_lost(&mut command, "not_sent");
    assert!(message.contains("nothing was done"), "{message}");
    assert_eq!(task_count(&env), 0);
    assert_eq!(env.status()["running"], false);
}

/// External design §19.5 (item 4): **a request that was sent and whose answer was lost says that
/// it may have taken effect, names what shows it, and is not run again,** under `manual` or
/// `on_demand`: the daemon applies it and closes without an answer (the debug seam), and is
/// stopped before the one resend. (`mutation: a lost answer reported as not_sent`; `mutation: a
/// lost answer run again`)
#[test]
fn ed_19_5_a_lost_answer_is_said_and_the_command_is_not_run_again() {
    for on_demand in [false, true] {
        let env = Env::new();
        if on_demand {
            serve_on_demand(&env);
        }
        let mut daemon = foreground_daemon(
            &env,
            &[(
                "MIMLYS_DAEMON_CUT_ANSWER",
                std::ffi::OsStr::new("create_task"),
            )],
        );
        let at = AtTheRequest::new(&env);
        at.go(&["spawned", "before-create_task"]);
        let mut command = at.new_task(&env);
        at.wait(&mut command, "after-create_task");
        assert!(wait_for(Duration::from_secs(120), || task_count(&env) == 1));
        assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
        assert_eq!(daemon.ended(), Some(0), "{}", daemon.stderr());
        at.go(&["after-create_task"]);
        let message = assert_lost(&mut command, "answer_lost");
        assert!(
            message.contains("may have taken effect")
                && message.contains("`mimlys task list` shows whether it did"),
            "{message}"
        );
        assert_eq!(task_count(&env), 1, "made once, and not again");
        assert_eq!(env.status()["running"], false, "nothing was started");
    }
}

/// A file that is removed when the test is done with it, however it ends.
#[cfg(unix)]
struct RemovedOnDrop(PathBuf);

#[cfg(unix)]
impl Drop for RemovedOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// External design §19.5 (handoff 018g-4, item 3): **a daemon that greets and never gives its
/// status** costs a report one look, no more. The test holds the store and plays the daemon: it
/// greets each client and then says nothing. (Unix: the test makes the socket.) (`mutation: a
/// status is waited for without a bound`)
#[cfg(unix)]
#[test]
fn ed_19_5_daemon_status_waits_one_look_for_a_status_that_does_not_come() {
    use mimlys::daemon::wire;
    use std::os::unix::net::UnixListener;
    let env = Env::new();
    first_daemon(&env);
    let socket = env.sockets()[0].clone();
    assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
    let data = env.data.path().join("data");
    let _holding = common::holding::Holding::daemon(&env.socket_dir(), &data);
    let listener = UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
    // Removed before the test's environment is, whose cleanup would ask this daemon to stop.
    let _socket = RemovedOnDrop(socket.clone());
    std::thread::spawn(move || {
        // Kept open: a connection that closed would end the client's wait.
        let mut open = Vec::new();
        while let Ok((mut stream, _)) = listener.accept() {
            let hello = wire::DaemonHello {
                protocol: wire::PROTOCOL.to_owned(),
                hello_version: wire::HELLO_VERSION,
                runtime_version: env!("CARGO_PKG_VERSION").to_owned(),
                config_hash: String::new(),
                salt: wire::new_salt().unwrap(),
            };
            let greeted = wire::write(&mut stream, &hello).is_ok()
                && wire::read::<wire::ClientHello>(&mut stream).is_ok();
            let answer = wire::HelloAnswer {
                accepted: true,
                refusal: None,
                writes_refused: None,
            };
            if greeted && wire::write(&mut stream, &answer).is_ok() {
                open.push(stream);
            }
        }
    });
    assert_reports_a_daemon_that_does_not_answer(&env, std::process::id());
}

/// A daemon that the test plays, holding the store (Unix: the test makes the socket): it greets
/// each client, takes the ones the test said it would, and refuses the others in its hello
/// because it is ending. It lives until [`PlayedDaemon::goes`].
#[cfg(unix)]
struct PlayedDaemon {
    takes: std::sync::Arc<std::sync::atomic::AtomicBool>,
    go: std::sync::Arc<std::sync::atomic::AtomicBool>,
    daemon: std::thread::JoinHandle<()>,
}

#[cfg(unix)]
impl PlayedDaemon {
    /// It takes the next client, and no other until [`PlayedDaemon::takes_one`].
    fn new(env: &Env) -> Self {
        use mimlys::daemon::wire;
        use std::os::unix::net::UnixListener;
        use std::sync::atomic::{AtomicBool, Ordering};
        first_daemon(env);
        let socket = env.sockets()[0].clone();
        assert_eq!(env.run(&["daemon", "stop"]).code(), 0);
        let data = env.data.path().join("data");
        let holding = common::holding::Holding::daemon(&env.socket_dir(), &data);
        let listener = UnixListener::bind(&socket).unwrap();
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let takes = std::sync::Arc::new(AtomicBool::new(true));
        let go = std::sync::Arc::new(AtomicBool::new(false));
        let (left, gone) = (std::sync::Arc::clone(&takes), std::sync::Arc::clone(&go));
        let daemon = std::thread::spawn(move || {
            while !gone.load(Ordering::SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                let hello = wire::DaemonHello {
                    protocol: wire::PROTOCOL.to_owned(),
                    hello_version: wire::HELLO_VERSION,
                    runtime_version: env!("CARGO_PKG_VERSION").to_owned(),
                    config_hash: String::new(),
                    salt: wire::new_salt().unwrap(),
                };
                if wire::write(&mut stream, &hello).is_err()
                    || wire::read::<wire::ClientHello>(&mut stream).is_err()
                {
                    continue;
                }
                let taken = left.swap(false, Ordering::SeqCst);
                let refusal = (!taken).then(|| wire::Refusal {
                    kind: wire::RefusalKind::Stopping,
                    message: "the daemon is stopping".to_owned(),
                    reference: None,
                });
                let _ = wire::write(
                    &mut stream,
                    &wire::HelloAnswer {
                        accepted: taken,
                        refusal,
                        writes_refused: None,
                    },
                );
            }
            std::fs::remove_file(&socket).unwrap();
            drop(listener);
            drop(holding);
        });
        Self { takes, go, daemon }
    }

    fn takes_one(&self) {
        self.takes.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    fn goes(self) {
        self.go.store(true, std::sync::atomic::Ordering::SeqCst);
        self.daemon.join().unwrap();
    }
}

/// How often `command` has said that it waits for a daemon.
#[cfg(unix)]
fn times_it_waited(command: &Spawned) -> usize {
    command.stderr().matches("waiting for it").count()
}

/// External design §19.5 (item 4): **a command that meets a daemon as it ends between finding it
/// and sending its request runs as with no daemon:** the daemon's refusal in its hello, because
/// it is ending, sends nothing. The played daemon takes the command's first look, refuses what
/// follows as ending, and goes once the command waits for it. (`mutation: an ending daemon's
/// refusal taken for the answer`)
#[cfg(unix)]
#[test]
fn ed_19_5_a_daemon_that_begins_to_end_before_the_request_is_sent_is_waited_out() {
    let env = Env::new();
    let daemon = PlayedDaemon::new(&env);
    let mut command = started_new_task(&env, &[]);
    wait_for(Duration::from_secs(120), || {
        times_it_waited(&command) > 0 || command.child.try_wait().unwrap().is_some()
    });
    daemon.goes();
    assert!(
        times_it_waited(&command) > 0,
        "{}\n{}",
        command.stdout(),
        command.stderr()
    );
    assert_made_one_task(&env, &mut command);
}

/// External design §19.5 (item 4): **a command is run again once for a request that was not
/// sent, and no more.** The played daemon takes the command's first look and refuses what follows
/// as ending; when the command, run again, waits for it, it takes that look too and refuses what
/// follows. The command fails `not_sent`, with no task made. (`mutation: a command run again
/// without end`)
#[cfg(unix)]
#[test]
fn ed_19_5_a_request_refused_twice_as_ending_is_not_run_a_third_time() {
    let env = Env::new();
    let daemon = PlayedDaemon::new(&env);
    let mut command = started_new_task(&env, &[]);
    wait_for(Duration::from_secs(60), || {
        times_it_waited(&command) > 0 || command.child.try_wait().unwrap().is_some()
    });
    assert_eq!(times_it_waited(&command), 1, "{}", command.stderr());
    daemon.takes_one();
    let ended = wait_for(Duration::from_secs(60), || {
        command.child.try_wait().unwrap().is_some()
    });
    let said = command.stderr();
    daemon.goes();
    assert!(ended, "{said}");
    assert_lost(&mut command, "not_sent");
    assert_eq!(task_count(&env), 0);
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

#[test]
fn req_cli_008_stop_waits_on_a_holder_it_cannot_tell_and_finds_the_store_free() {
    for _ in 0..30 {
        req_cli_008_stop_waits_on_a_holder_it_cannot_tell_and_finds_the_store_free_once();
    }
}

#[test]
fn req_cli_008_stop_that_cannot_tell_who_holds_the_store_does_not_say_no_daemon_runs() {
    for _ in 0..30 {
        req_cli_008_stop_that_cannot_tell_who_holds_the_store_does_not_say_no_daemon_runs_once();
    }
}

#[test]
fn ed_19_5_a_command_beside_an_ending_daemon_waits_while_it_cannot_tell_who_holds() {
    for _ in 0..30 {
        ed_19_5_a_command_beside_an_ending_daemon_waits_while_it_cannot_tell_who_holds_once();
    }
}
