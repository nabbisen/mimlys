//! On-demand start (handoff 014d, item 3; RFC 014, Amendment 1; external design §19.5, §20;
//! REQ-CLI-008): with `[runtime] serve = "on_demand"` the first command that finds no daemon starts
//! one and goes through it; two at once leave one, the store's lock deciding; a start that fails is
//! said and runs nothing embedded; `manual` (the default) never starts one. On every platform.

use serde_json::Value;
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
    /// A store with a fake backend that completes whatever it is asked, and `serve` as given.
    fn new(serve: Option<&str>) -> Self {
        let data = tempfile::tempdir().unwrap();
        let script = data.path().join("script.json");
        std::fs::write(
            &script,
            r#"[{"decision": "complete", "summary": "done"}, {"decision": "complete", "summary": "done"}, {"decision": "complete", "summary": "done"}, {"decision": "complete", "summary": "done"}]"#,
        )
        .unwrap();
        let serve = serve.map_or_else(String::new, |s| format!("serve = {s:?}\n"));
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 1\n[runtime]\ndata_dir = {:?}\n{serve}[backend]\nkind = \"fake\"\nscript = {:?}\n",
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

    fn command(&self, args: &[&str], envs: &[(&str, &str)]) -> Command {
        let mut cmd = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"))
            // A daemon a test leaves ends by itself (the debug seam of LIM-O13).
            .env("MIMLYS_DAEMON_IDLE_MS", "60000");
        for (k, v) in envs {
            cmd.env(k, v);
        }
        cmd
    }

    fn run(&self, args: &[&str]) -> common::Bounded {
        self.run_with(args, &[])
    }

    fn run_with(&self, args: &[&str], envs: &[(&str, &str)]) -> common::Bounded {
        run_bounded(&mut self.command(args, envs), self.data.path())
    }

    fn scope(&self, name: &str) -> String {
        let dir = self.data.path().join(name);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "fn a() {}\n").unwrap();
        dir.to_string_lossy().into_owned()
    }

    /// `daemon status --json`'s daemon object.
    fn status(&self) -> Value {
        let out = self.run(&["--json", "daemon", "status"]);
        assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
        serde_json::from_str::<Value>(out.stdout.trim()).unwrap()["daemon"].clone()
    }

    /// The ids of the tasks, as `task list` says them (it reads the store, and starts nothing).
    fn tasks(&self) -> Vec<String> {
        let out = self.run(&["--json", "task", "list"]);
        assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
        serde_json::from_str::<Value>(out.stdout.trim())
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["task_id"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The daemons recorded in the registry's directory, by pid.
    fn recorded_daemons(&self) -> Vec<u64> {
        std::fs::read_dir(self.registry.path())
            .map(|d| {
                d.flatten()
                    .filter(|e| e.path().extension().is_some_and(|x| x == "daemon"))
                    .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                    .filter_map(|t| serde_json::from_str::<Value>(&t).ok())
                    .filter_map(|v| v["pid"].as_u64())
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let out = self.run(&["--json", "daemon", "status"]);
        let pid = serde_json::from_str::<Value>(out.stdout.trim())
            .ok()
            .and_then(|v| v["daemon"]["pid"].as_u64())
            .and_then(|p| u32::try_from(p).ok());
        let _ = self.run(&["daemon", "stop"]);
        if let Some(pid) = pid {
            std::thread::sleep(Duration::from_millis(300));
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
        std::thread::sleep(Duration::from_millis(100));
    }
    done()
}

/// The pid a command says it started a daemon with: the word after `(pid ` in its standard error.
fn started_pid(stderr: &str) -> Option<u64> {
    let line = stderr
        .lines()
        .find(|l| l.contains("started a daemon for this data directory (pid "))?;
    let after = line.split("(pid ").nth(1)?;
    after
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

/// REQ-CLI-008, external design §19.5: **the first command that finds no daemon starts one**, says so
/// once with its pid, and sends its request through it; **the second uses that daemon** and says
/// nothing of starting one; the daemon outlives the command that started it. A command that only
/// reads starts nothing.
#[test]
fn req_cli_008_with_on_demand_the_first_client_starts_a_daemon_and_the_second_uses_it() {
    let env = Env::new(Some("on_demand"));
    // Readers start nothing, `daemon status` neither.
    assert_eq!(env.tasks().len(), 0);
    assert_eq!(env.run(&["status"]).code(), 0);
    assert_eq!(env.status()["running"], false);
    assert!(env.recorded_daemons().is_empty());

    let first_scope = env.scope("first");
    let first = env.run(&["--json", "run", "goal", "--detach", "--scope", &first_scope]);
    assert_eq!(first.code(), 0, "{}\n{}", first.stdout, first.stderr);
    let pid = started_pid(&first.stderr).unwrap_or_else(|| panic!("{}", first.stderr));
    assert_eq!(
        first.stderr.matches("started a daemon").count(),
        1,
        "{}",
        first.stderr
    );
    // The daemon outlives the command: it runs, is the one the command named, and has the task.
    let status = env.status();
    assert_eq!(status["running"], true, "{status}");
    assert_eq!(status["pid"].as_u64(), Some(pid), "{status}");

    let second_scope = env.scope("second");
    let second = env.run(&[
        "--json",
        "run",
        "goal",
        "--detach",
        "--scope",
        &second_scope,
    ]);
    assert_eq!(second.code(), 0, "{}\n{}", second.stdout, second.stderr);
    assert!(
        !second.stderr.contains("started a daemon"),
        "the second command used the daemon: {}",
        second.stderr
    );
    assert_eq!(env.status()["pid"].as_u64(), Some(pid));
    assert_eq!(env.recorded_daemons(), vec![pid]);
    assert!(
        wait_for(Duration::from_secs(60), || env.tasks().len() == 2),
        "both tasks were made through the daemon"
    );
}

/// REQ-CLI-008, external design §19.5: **two commands at once leave one daemon**: each starts one
/// (the test makes them start at the same instant), the store's lock decides, the second daemon
/// ends naming the first, and its command goes through the first. Exactly one says that it started
/// a daemon, and both of their tasks exist. (`mutation: the store's lock not taken`)
#[test]
fn req_cli_008_two_clients_at_once_leave_one_daemon_and_both_go_through_it() {
    let env = Env::new(Some("on_demand"));
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
        + 4000;
    let at = at.to_string();
    let scopes = [env.scope("one"), env.scope("two")];
    let results: Vec<common::Bounded> = std::thread::scope(|s| {
        let handles: Vec<_> = scopes
            .iter()
            .map(|scope| {
                let (env, at) = (&env, &at);
                s.spawn(move || {
                    env.run_with(
                        &["--json", "run", "goal", "--detach", "--scope", scope],
                        &[("MIMLYS_ON_DEMAND_SPAWN_AT_MS", at.as_str())],
                    )
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for r in &results {
        assert_eq!(r.code(), 0, "{}\n{}", r.stdout, r.stderr);
    }
    let said: Vec<_> = results
        .iter()
        .filter_map(|r| started_pid(&r.stderr))
        .collect();
    assert_eq!(
        said.len(),
        1,
        "exactly one command started the daemon: {:?}",
        results
            .iter()
            .map(|r| r.stderr.as_str())
            .collect::<Vec<_>>()
    );
    let daemons = env.recorded_daemons();
    assert_eq!(daemons, vec![said[0]], "one daemon, the one that was said");
    assert_eq!(env.status()["pid"].as_u64(), Some(said[0]));
    assert!(
        wait_for(Duration::from_secs(60), || env.tasks().len() == 2),
        "both commands' tasks exist"
    );
}

/// REQ-CLI-008, external design §19.5: **the store's lock decides between two daemons**, and the
/// second ends: a client that began before the first daemon was there (it saw the store free) starts
/// its own daemon while the first runs. That daemon finds the store held and ends; its client goes
/// through the first and says nothing of having started one; one daemon is left, beyond the second
/// one's own end. (`mutation: the store's lock not taken`)
#[test]
fn req_cli_008_a_second_daemon_started_beside_the_first_ends_and_its_client_uses_the_first() {
    let env = Env::new(Some("on_demand"));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let (first_at, second_at) = ((now + 4000).to_string(), (now + 9000).to_string());
    let scopes = [env.scope("one"), env.scope("two")];
    let results: Vec<common::Bounded> = std::thread::scope(|s| {
        let handles: Vec<_> = scopes
            .iter()
            .zip([&first_at, &second_at])
            .map(|(scope, at)| {
                let env = &env;
                s.spawn(move || {
                    env.run_with(
                        &["--json", "run", "goal", "--detach", "--scope", scope],
                        &[("MIMLYS_ON_DEMAND_SPAWN_AT_MS", at.as_str())],
                    )
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for r in &results {
        assert_eq!(r.code(), 0, "{}\n{}", r.stdout, r.stderr);
    }
    let first = started_pid(&results[0].stderr).expect("the first command started the daemon");
    assert!(
        started_pid(&results[1].stderr).is_none(),
        "the second used the first's daemon: {}",
        results[1].stderr
    );
    // The second daemon (it was started; the lock refused it) is given the time it needs to end or
    // to show itself: a negative has no state to wait for, so the wait is bounded and generous.
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(env.recorded_daemons(), vec![first], "one daemon is left");
    assert!(wait_for(Duration::from_secs(60), || env.tasks().len() == 2));
}

/// The directory of a daemon held on its way to the store (the debug seam of handoff 018g-3):
/// the daemon writes its pid to `<step>` and goes on once `go-<step>` is there, for the steps
/// `before` (the lock is not yet tried) and `gave-up` (it saw a daemon hold the store, and
/// ends). A daemon whose `go-` file is there already is not held.
struct AtTheStore(PathBuf);

impl AtTheStore {
    fn new(env: &Env) -> Self {
        let dir = env.data.path().join("at-the-store");
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// What a command is given so that the daemon it starts is held. The daemon's wait for the
    /// lock is longer than a test waits: only giving up ends it in time.
    fn envs(&self) -> [(&str, &str); 2] {
        [
            ("MIMLYS_DAEMON_HOLD_AT_THE_STORE", self.0.to_str().unwrap()),
            ("MIMLYS_DAEMON_LOCK_WAIT_MS", "600000"),
        ]
    }

    /// The pid of the daemon that has reached `step`.
    fn reached(&self, step: &str) -> u32 {
        let file = self.0.join(step);
        assert!(
            wait_for(Duration::from_secs(120), || file.exists()),
            "no daemon reached `{step}`"
        );
        std::fs::read_to_string(file).unwrap().parse().unwrap()
    }

    fn go(&self, step: &str) {
        std::fs::write(self.0.join(format!("go-{step}")), b"go").unwrap();
    }
}

impl Drop for AtTheStore {
    /// A test that fails leaves no daemon held.
    fn drop(&mut self) {
        self.go("before");
        self.go("gave-up");
    }
}

/// REQ-CLI-008, external design §19.5 (handoff 018g-3, item 1): **of two starts at once, the
/// daemon that loses ends at once and is not there to take the store after the first is
/// stopped.** One command's daemon is held before it tries the lock; another command starts the
/// daemon that gets it, and both commands go through that one. The held daemon, let go, gives up
/// while the first still serves, and has ended before the first is stopped. (`mutation: a daemon
/// waits for a store a daemon holds`)
#[test]
fn req_cli_008_the_daemon_that_loses_has_ended_before_the_first_is_stopped() {
    let env = Env::new(Some("on_demand"));
    let held = AtTheStore::new(&env);
    let (one, two) = (env.scope("one"), env.scope("two"));
    let (loser, first) = std::thread::scope(|s| {
        let waiting = s.spawn(|| {
            env.run_with(
                &["--json", "run", "goal", "--detach", "--scope", &one],
                &held.envs(),
            )
        });
        let loser = held.reached("before");
        let first = env.run(&["--json", "run", "goal", "--detach", "--scope", &two]);
        assert_eq!(first.code(), 0, "{}\n{}", first.stdout, first.stderr);
        // The command whose daemon is held goes through the one that serves.
        let waiting = waiting.join().unwrap();
        assert_eq!(waiting.code(), 0, "{}\n{}", waiting.stdout, waiting.stderr);
        assert!(started_pid(&waiting.stderr).is_none(), "{}", waiting.stderr);
        (loser, started_pid(&first.stderr).expect("it started one"))
    });
    assert!(wait_for(Duration::from_secs(60), || env.tasks().len() == 2));
    held.go("before");
    assert_eq!(held.reached("gave-up"), loser);
    assert_eq!(env.status()["pid"].as_u64(), Some(first), "it still serves");
    held.go("gave-up");
    assert!(
        wait_for(Duration::from_secs(60), || !common::pid_alive(loser)),
        "the daemon that lost did not end"
    );
    let stopped = env.run(&["--json", "daemon", "stop"]);
    assert_eq!(stopped.code(), 0, "{}\n{}", stopped.stdout, stopped.stderr);
    assert_eq!(
        mimlys_persist::lock_state(&env.data.path().join("data")),
        mimlys_persist::LockState::Free
    );
}

/// REQ-CLI-008, external design §19.5 (item 1): **a client whose daemon gave up for a daemon
/// that has ended meanwhile starts another, and is served by it:** nobody else will. The test is
/// the holder: it takes the store before the client's daemon tries it, and releases it before
/// that daemon has ended, so that the client finds the store free and its daemon gone. For a
/// command that runs a task under `on_demand`, and for `daemon start`. (`mutation: a daemon that
/// lost the store taken for a start that failed`)
#[test]
fn req_cli_008_a_client_whose_daemon_lost_to_one_that_ended_starts_another() {
    for explicit in [false, true] {
        let env = Env::new((!explicit).then_some("on_demand"));
        let held = AtTheStore::new(&env);
        let data = env.data.path().join("data");
        let scope = env.scope("work");
        let args: &[&str] = if explicit {
            &["--json", "daemon", "start"]
        } else {
            &["--json", "run", "goal", "--detach", "--scope", &scope]
        };
        let (out, loser) = std::thread::scope(|s| {
            let client = s.spawn(|| env.run_with(args, &held.envs()));
            held.reached("before");
            let holding = common::holding::Holding::daemon(&env.registry.path(), &data);
            held.go("before");
            let loser = held.reached("gave-up");
            drop(holding);
            held.go("gave-up");
            (client.join().unwrap(), loser)
        });
        assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
        let status = env.status();
        assert_eq!(status["running"], true, "{status}\n{}", out.stderr);
        assert_ne!(status["pid"].as_u64(), Some(u64::from(loser)));
        if explicit {
            let value: Value = serde_json::from_str(out.stdout.trim()).unwrap();
            assert_eq!(value["daemon"]["already_running"], false, "{value}");
            assert_eq!(value["daemon"]["pid"], status["pid"], "{value}");
        } else {
            assert!(wait_for(Duration::from_secs(60), || env.tasks().len() == 1));
        }
    }
}

/// REQ-CLI-008, external design §19.5 (item 1): **`daemon start` whose daemon lost to one that
/// does not answer yet waits for it:** here it never does, and releases the store while the
/// command waits, which then starts one. (`mutation: a start fails while a daemon holds the
/// store`)
#[test]
fn req_cli_008_a_start_waits_while_a_daemon_holds_the_store_without_answering() {
    // THROWAWAY (not for merge): the test 30 times, counting failures.
    let mut failures = Vec::new();
    for i in 0..30 {
        let env = Env::new(None);
        let held = AtTheStore::new(&env);
        let data = env.data.path().join("data");
        held.go("before");
        let holding = common::holding::Holding::daemon(&env.registry.path(), &data);
        let out = std::thread::scope(|s| {
            let client = s.spawn(|| env.run_with(&["--json", "daemon", "start"], &held.envs()));
            held.reached("gave-up");
            held.go("gave-up");
            std::thread::sleep(Duration::from_secs(2));
            drop(holding);
            client.join().unwrap()
        });
        let running = env.status()["running"] == true;
        if out.code() != 0 || !running {
            failures.push(format!(
                "iteration {i}: code {} running {running}\n{}\n{}",
                out.code(),
                out.stdout,
                out.stderr
            ));
        }
    }
    println!("THROWAWAY: 30 iterations, {} failed", failures.len());
    assert!(
        failures.is_empty(),
        "THROWAWAY: 30 iterations, {} failed:\n{}",
        failures.len(),
        failures.join("\n----\n")
    );
}

/// REQ-CLI-008, external design §19.5 (018f-4, "A holder that cannot be told is not taken for
/// something else"): **`daemon start` whose daemon lost the store to a registered holder waits
/// while it cannot be told who holds the store,** as it waits for a daemon that does not answer:
/// the lock cannot be tested for a time, or the registry cannot be read for a time (the debug
/// seams), and the holder then releases the store, and the command starts a daemon. A start that
/// fails on such a look is the failure of 018f-3's run on Windows. (`mutation: Unknown acted on as
/// Other again`; `mutation: a registry that cannot be read named no daemon`)
#[test]
fn req_cli_008_a_start_waits_while_who_holds_the_store_cannot_be_told() {
    for seam in [
        "MIMLYS_PRETEND_LOCK_UNTESTED_MS",
        "MIMLYS_PRETEND_REGISTRY_UNREAD_MS",
    ] {
        let env = Env::new(None);
        let held = AtTheStore::new(&env);
        let data = env.data.path().join("data");
        held.go("before");
        let holding = common::holding::Holding::daemon(&env.registry.path(), &data);
        // The look cannot tell for 1.5 s from the command's first look; the holder releases the
        // store after 2 s from the daemon's giving up. A command that acts on what it could not
        // tell has ended by then.
        let mut envs = held.envs().to_vec();
        envs.push((seam, "1500"));
        let out = std::thread::scope(|s| {
            let client = s.spawn(|| env.run_with(&["--json", "daemon", "start"], &envs));
            held.reached("gave-up");
            held.go("gave-up");
            std::thread::sleep(Duration::from_secs(2));
            drop(holding);
            client.join().unwrap()
        });
        assert_eq!(out.code(), 0, "{seam}: {}\n{}", out.stdout, out.stderr);
        assert_eq!(env.status()["running"], true, "{seam}");
    }
}

/// REQ-CLI-008, external design §19.5 (018f-4): **a holder with no record to read is not taken
/// for something else.** A holder on its way out removes its record before it releases the lock,
/// and a slow close keeps it so for longer than a look is confirmed in: this is what failed on
/// Windows (`Held(None)`, five looks). (`mutation: a holder with no record named no daemon`)
#[test]
fn req_cli_008_a_start_waits_while_the_holder_has_no_record() {
    let env = Env::new(None);
    let held = AtTheStore::new(&env);
    let data = env.data.path().join("data");
    held.go("before");
    let holding = common::holding::Holding::daemon(&env.registry.path(), &data);
    let out = std::thread::scope(|s| {
        let client = s.spawn(|| env.run_with(&["--json", "daemon", "start"], &held.envs()));
        held.reached("gave-up");
        std::fs::remove_file(data.join(mimlys_persist::sqlite::HOLDER_FILE)).unwrap();
        held.go("gave-up");
        std::thread::sleep(Duration::from_secs(2));
        drop(holding);
        client.join().unwrap()
    });
    assert_eq!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(env.status()["running"], true);
}

/// REQ-CLI-008 (item 1): **`daemon start` beside a command that runs embedded fails,** as it
/// did, naming the holder, and does not wait for it beyond the daemon's own wait for the lock
/// (LIM-O3). (`mutation: a start waits for a store that no daemon holds`)
#[test]
fn req_cli_008_a_start_beside_an_embedded_command_fails_naming_it() {
    let env = Env::new(None);
    let data = env.data.path().join("data");
    let holding = common::holding::Holding::embedded(&data);
    let begun = std::time::Instant::now();
    let out = env.run(&["--json", "daemon", "start"]);
    assert_eq!(out.code(), 1, "{}\n{}", out.stdout, out.stderr);
    let value: Value = serde_json::from_str(out.stdout.trim()).unwrap();
    assert_eq!(value["error"]["kind"], "conflict", "{value}");
    assert_eq!(
        value["error"]["detail"]["holder_pid"].as_u64(),
        Some(u64::from(std::process::id())),
        "{value}"
    );
    // Far less than the wait for a daemon to answer (LIM-O23), with room for a loaded machine.
    assert!(
        begun.elapsed() < Duration::from_secs(90),
        "{:?}",
        begun.elapsed()
    );
    drop(holding);
}

/// REQ-CLI-008, external design §19.5, §20: **a start that fails is said, and the command does not
/// run embedded**: it exits 1 with the daemon's own reason, no task was made (an embedded run
/// would have made one), and no daemon runs. (`mutation: on-demand falling back to embedded after
/// a failed start`)
#[test]
fn req_cli_008_a_start_that_fails_is_said_and_runs_nothing_embedded() {
    let env = Env::new(Some("on_demand"));
    let scope = env.scope("work");
    let failed = env.run_with(
        &["run", "goal", "--scope", &scope],
        &[(
            "MIMLYS_DAEMON_START_FAILS",
            "there is no room for a daemon here",
        )],
    );
    assert_eq!(failed.code(), 1, "{}\n{}", failed.stdout, failed.stderr);
    assert!(
        failed.stderr.contains("the daemon did not start")
            && failed.stderr.contains("there is no room for a daemon here"),
        "{}",
        failed.stderr
    );
    assert!(
        env.tasks().is_empty(),
        "nothing ran embedded: {:?}",
        env.tasks()
    );
    assert_eq!(env.status()["running"], false);
}

/// What a start that failed says, as `--json` for `daemon start` and for the on-demand start of a
/// command that runs a task: the kind of the error, its component and its detail.
fn start_fails_as(env: &Env, how: &str) -> [Value; 2] {
    let seam = [
        (
            "MIMLYS_DAEMON_START_FAILS",
            "the daemon says why it cannot start",
        ),
        ("MIMLYS_DAEMON_START_FAILS_AS", how),
    ];
    let scope = env.scope("work");
    let started = env.run_with(&["--json", "daemon", "start"], &seam);
    assert_eq!(started.code(), 1, "{}\n{}", started.stdout, started.stderr);
    let on_demand = env.run_with(&["--json", "run", "goal", "--scope", &scope], &seam);
    assert_eq!(
        on_demand.code(),
        1,
        "{}\n{}",
        on_demand.stdout,
        on_demand.stderr
    );
    assert!(
        env.tasks().is_empty(),
        "nothing ran embedded: {:?}",
        env.tasks()
    );
    [started, on_demand].map(|out| serde_json::from_str::<Value>(out.stdout.trim()).unwrap())
}

/// REQ-CLI-010, external design §18 (handoff 018a-5): **a daemon that did not start says the kind
/// its own process gave**, carried as a field of the error document the process writes, and never
/// read from its words: a daemon that cannot start for a setting it cannot use is
/// `invalid_request`, one that refuses a place is `denied` with its reason and path, one that said
/// `unavailable` keeps its component, and a defect is `internal`, in `daemon start` and in the
/// on-demand start alike, on every platform. (`mutation: a daemon start's kind replaced by
/// unavailable`)
#[test]
fn req_cli_010_a_daemon_that_did_not_start_says_the_kind_its_process_gave() {
    let env = Env::new(Some("on_demand"));
    for how in ["invalid_request", "denied", "unavailable", "internal"] {
        for document in start_fails_as(&env, how) {
            let error = &document["error"];
            assert_eq!(error["kind"], how, "{document}");
            let message = error["message"].as_str().unwrap();
            assert!(
                message
                    .starts_with("the daemon did not start: the daemon says why it cannot start"),
                "{document}"
            );
            match how {
                "denied" => assert_eq!(
                    error["detail"],
                    serde_json::json!({
                        "reason": "untrusted_place",
                        "path": "a-place-the-daemon-refuses",
                    }),
                    "{document}"
                ),
                // The component its own process named, not `daemon`.
                "unavailable" => assert_eq!(
                    error["detail"],
                    serde_json::json!({ "component": "model_backend" }),
                    "{document}"
                ),
                _ => assert_eq!(error["detail"], serde_json::json!({}), "{document}"),
            }
        }
    }
    // In words: the kind is the first thing said, and a daemon that is not a defect does not say
    // "report it" (the tail of an `internal` error, once, and only there).
    let tail = "report it at";
    for (how, internal) in [
        ("invalid_request", false),
        ("denied", false),
        ("internal", true),
    ] {
        let out = env.run_with(
            &["daemon", "start"],
            &[
                (
                    "MIMLYS_DAEMON_START_FAILS",
                    "the daemon says why it cannot start",
                ),
                ("MIMLYS_DAEMON_START_FAILS_AS", how),
            ],
        );
        assert_eq!(out.code(), 1, "{}\n{}", out.stdout, out.stderr);
        assert!(
            out.stderr
                .starts_with(&format!("error ({how}): the daemon did not start: ")),
            "{}",
            out.stderr
        );
        assert_eq!(
            out.stderr.matches(tail).count(),
            usize::from(internal),
            "{}",
            out.stderr
        );
    }
}

/// REQ-CLI-010, external design §18 (handoff 018a-5): a daemon whose process **ended without saying
/// a kind** (it was killed, or it crashed: here, it exits with code 3 and says nothing) is
/// `unavailable`, `component: "daemon"`, with its exit code in the words and the command that
/// helps, in `daemon start` and in the on-demand start.
#[test]
fn req_cli_010_a_daemon_that_ended_without_saying_a_kind_is_unavailable_daemon() {
    let env = Env::new(Some("on_demand"));
    for document in start_fails_as(&env, "silent") {
        let error = &document["error"];
        assert_eq!(error["kind"], "unavailable", "{document}");
        assert_eq!(
            error["detail"],
            serde_json::json!({ "component": "daemon" }),
            "{document}"
        );
        let message = error["message"].as_str().unwrap();
        assert!(
            message.contains("its process ended with code 3")
                && message.contains("`mimlys daemon status`"),
            "{document}"
        );
    }
}

/// REQ-CLI-008: **`manual` (the default) never starts a daemon**: without one, `--detach` is refused
/// (it needs a daemon), and a command that runs tasks runs embedded; none is started by either.
#[test]
fn req_cli_008_manual_never_starts_a_daemon() {
    let env = Env::new(None);
    let scope = env.scope("work");
    let refused = env.run(&["run", "goal", "--detach", "--scope", &scope]);
    assert_eq!(refused.code(), 1, "{}\n{}", refused.stdout, refused.stderr);
    assert!(refused.stderr.contains("daemon"), "{}", refused.stderr);
    let embedded = env.run(&["--json", "run", "goal", "--scope", &scope]);
    assert_eq!(
        embedded.code(),
        0,
        "{}\n{}",
        embedded.stdout,
        embedded.stderr
    );
    assert!(!embedded.stderr.contains("started a daemon"));
    assert_eq!(env.status()["running"], false);
    assert!(env.recorded_daemons().is_empty());
    // The word `manual` written out is the same.
    let written = Env::new(Some("manual"));
    let scope = written.scope("work");
    assert_eq!(
        written
            .run(&["--json", "run", "goal", "--scope", &scope])
            .code(),
        0
    );
    assert_eq!(written.status()["running"], false);
}

/// An unknown word of `[runtime] serve` is an error of the configuration, naming the key.
#[test]
fn ed_19_1_an_unknown_serve_word_is_a_configuration_error() {
    let env = Env::new(Some("sometimes"));
    let out = env.run(&["status"]);
    assert_ne!(out.code(), 0, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stderr.contains("sometimes") && out.stderr.contains("on_demand"),
        "the word and the words it may be are named: {}",
        out.stderr
    );
}
