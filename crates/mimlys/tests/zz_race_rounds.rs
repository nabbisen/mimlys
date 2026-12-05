//! Throwaway (handoff 018g-3): real commands raced against a daemon that starts or ends, with no
//! forced order, run on `main` and on the branch. Not part of the product.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

mod common;

struct World {
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

struct Done {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl World {
    fn new(serve: &str) -> Self {
        let data = tempfile::tempdir().unwrap();
        let script = data.path().join("script.json");
        std::fs::write(&script, r#"[{"decision": "complete", "summary": "done"}]"#).unwrap();
        std::fs::create_dir_all(data.path().join("scope")).unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 1\n[runtime]\ndata_dir = {:?}\nserve = {serve:?}\n[backend]\nkind = \"fake\"\nscript = {:?}\n",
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

    /// A scope of its own for each command: two active tasks may not share one.
    fn scope(&self) -> String {
        let scope = self
            .data
            .path()
            .join("scope")
            .join(format!("s{}", unique()));
        std::fs::create_dir_all(&scope).unwrap();
        scope.to_string_lossy().into_owned()
    }

    fn run(&self, args: &[&str], envs: &[(&str, &str)]) -> Done {
        let out = self.data.path().join(format!("o-{}", unique()));
        let err = self.data.path().join(format!("e-{}", unique()));
        let mut cmd: Command = common::mimlys_in(&self.registry);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", env!("CARGO_BIN_EXE_mimlys-worker"))
            .envs(envs.iter().copied())
            .stdin(Stdio::null())
            .stdout(std::fs::File::create(&out).unwrap())
            .stderr(std::fs::File::create(&err).unwrap());
        let mut child = cmd.spawn().unwrap();
        let begun = Instant::now();
        let code = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status.code();
            }
            if begun.elapsed() > Duration::from_secs(180) {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        let read = |p: &PathBuf| {
            let mut s = String::new();
            if let Ok(mut f) = std::fs::File::open(p) {
                let _ = f.read_to_string(&mut s);
            }
            s
        };
        Done {
            code,
            stdout: read(&out),
            stderr: read(&err),
        }
    }

    fn free(&self) -> bool {
        mimlys_persist::lock_state(&self.data.path().join("data"))
            == mimlys_persist::LockState::Free
    }

    /// Ends whatever daemon is left and waits for the store.
    fn quiet(&self) -> bool {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(60) {
            let _ = self.run(&["daemon", "stop"], &[]);
            std::thread::sleep(Duration::from_millis(100));
            if self.free() {
                return true;
            }
        }
        false
    }

    fn tasks(&self) -> usize {
        let done = self.run(&["--json", "task", "list"], &[]);
        serde_json::from_str::<serde_json::Value>(done.stdout.trim())
            .ok()
            .and_then(|v| v.as_array().map(Vec::len))
            .unwrap_or(usize::MAX)
    }
}

fn unique() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}

fn why(done: &Done) -> String {
    let text = serde_json::from_str::<serde_json::Value>(done.stdout.trim())
        .ok()
        .and_then(|v| {
            v.get("error")
                .map(|e| format!("{} {}", e["kind"], e["message"]))
        })
        .unwrap_or_else(|| done.stderr.lines().last().unwrap_or("").to_owned());
    // Temporary paths and ids differ from round to round: they are cut, so that kinds add up.
    let text = text.split("; its log is").next().unwrap_or_default();
    let text = if text.contains(" is active on an overlapping scope") {
        "overlapping scope"
    } else {
        text
    };
    let text: String = text.chars().filter(|c| !c.is_ascii_digit()).collect();
    format!(
        "exit {:?}: {}",
        done.code,
        text.chars().take(170).collect::<String>()
    )
}

#[derive(Default)]
struct Sum {
    rounds: usize,
    commands: usize,
    ok: usize,
    waited: usize,
    made_more: usize,
    made_fewer: usize,
    not_quiet: usize,
    longest: Duration,
    failures: BTreeMap<String, usize>,
}

impl Sum {
    fn count(&mut self, done: &Done, took: Duration) {
        self.commands += 1;
        self.longest = self.longest.max(took);
        if done.stderr.contains("waiting for it") {
            self.waited += 1;
        }
        if done.code == Some(0) {
            self.ok += 1;
        } else {
            // The first failure of each kind is printed whole, with the daemon's log.
            let why = why(done);
            if !self.failures.contains_key(&why) {
                println!(
                    "\n--- sample failure\nstdout: {}\nstderr: {}",
                    done.stdout, done.stderr
                );
                let log = done
                    .stdout
                    .split("its log is ")
                    .nth(1)
                    .and_then(|r| r.split(';').next())
                    .and_then(|path| std::fs::read_to_string(path).ok())
                    .unwrap_or_default();
                for line in log.lines().filter(|l| !l.contains("client connected")) {
                    println!("log: {line}");
                }
            }
            *self.failures.entry(why).or_default() += 1;
        }
    }

    /// The round's tasks against the commands that succeeded: more is a request run twice.
    fn tasks(&mut self, made: usize, succeeded: usize) {
        if made > succeeded {
            self.made_more += 1;
        }
        if made < succeeded {
            self.made_fewer += 1;
        }
    }

    fn print(&self, name: &str) {
        println!(
            "=== {name}: rounds {}, commands {}, succeeded {}, failed {}, said it waited {}, rounds with more tasks than successes {}, with fewer {}, rounds whose store stayed held {}, longest command {:?}",
            self.rounds,
            self.commands,
            self.ok,
            self.commands - self.ok,
            self.waited,
            self.made_more,
            self.made_fewer,
            self.not_quiet,
            self.longest,
        );
        for (failure, n) in &self.failures {
            println!("{n:8}  {failure}");
        }
    }
}

fn rounds() -> usize {
    std::env::var("ZZ_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100)
}

/// Item 1: two commands at once under `on_demand`, from no daemon.
#[test]
fn zz_two_at_once() {
    let mut sum = Sum::default();
    for _ in 0..rounds() {
        let world = World::new("on_demand");
        let at = (SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_millis()
            + 300)
            .to_string();
        let results: Vec<(Done, Duration)> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..2)
                .map(|_| {
                    let (world, at) = (&world, &at);
                    let scope = world.scope();
                    s.spawn(move || {
                        let begun = Instant::now();
                        let done = world.run(
                            &["--json", "run", "goal", "--detach", "--scope", &scope],
                            &[("MIMLYS_ON_DEMAND_SPAWN_AT_MS", at.as_str())],
                        );
                        (done, begun.elapsed())
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        sum.rounds += 1;
        let before = sum.ok;
        for (done, took) in &results {
            sum.count(done, *took);
        }
        let succeeded = sum.ok - before;
        if !world.quiet() {
            sum.not_quiet += 1;
        }
        sum.tasks(world.tasks(), succeeded);
    }
    sum.print("two commands at once, on_demand");
}

/// Item 5: commands that arrive while a `daemon stop` ends the daemon.
fn beside_a_stop(serve: &str) {
    let mut sum = Sum::default();
    for round in 0..rounds() {
        let world = World::new(serve);
        assert_eq!(world.run(&["daemon", "start"], &[]).code, Some(0));
        let results: Vec<(Done, Duration)> = std::thread::scope(|s| {
            let stop = {
                let world = &world;
                s.spawn(move || world.run(&["daemon", "stop"], &[]))
            };
            let handles: Vec<_> = (0..4u64)
                .map(|n| {
                    let world = &world;
                    let scope = world.scope();
                    let delay = (round as u64 * 7 + n * 11) % 45;
                    s.spawn(move || {
                        std::thread::sleep(Duration::from_millis(delay));
                        let begun = Instant::now();
                        let done = world.run(
                            &["--json", "task", "new", "--hold", "goal", "--scope", &scope],
                            &[],
                        );
                        (done, begun.elapsed())
                    })
                })
                .collect();
            let results = handles.into_iter().map(|h| h.join().unwrap()).collect();
            let _ = stop.join().unwrap();
            results
        });
        sum.rounds += 1;
        let before = sum.ok;
        for (done, took) in &results {
            sum.count(done, *took);
        }
        let succeeded = sum.ok - before;
        if !world.quiet() {
            sum.not_quiet += 1;
        }
        sum.tasks(world.tasks(), succeeded);
    }
    sum.print(&format!("four commands beside daemon stop, {serve}"));
}

#[test]
fn zz_beside_a_stop_manual() {
    beside_a_stop("manual");
}

#[test]
fn zz_beside_a_stop_on_demand() {
    beside_a_stop("on_demand");
}

/// Item 5: one command that arrives about when the daemon exits for idleness.
fn beside_an_idle_exit(serve: &str) {
    let mut sum = Sum::default();
    for round in 0..rounds() {
        let world = World::new(serve);
        // One second: with a shorter one a slow runner's daemon exits before `daemon start`
        // has greeted it.
        let idle = [("MIMLYS_DAEMON_IDLE_MS", "1000")];
        assert_eq!(world.run(&["daemon", "start"], &idle).code, Some(0));
        // `daemon start` returns after its last look, which began the idle time again.
        std::thread::sleep(Duration::from_millis(940 + (round as u64 * 7) % 120));
        let scope = world.scope();
        let begun = Instant::now();
        let done = world.run(
            &["--json", "task", "new", "--hold", "goal", "--scope", &scope],
            &idle,
        );
        sum.rounds += 1;
        sum.count(&done, begun.elapsed());
        if !world.quiet() {
            sum.not_quiet += 1;
        }
        sum.tasks(world.tasks(), usize::from(done.code == Some(0)));
    }
    sum.print(&format!("a command beside an idle exit, {serve}"));
}

#[test]
fn zz_beside_an_idle_exit_manual() {
    beside_an_idle_exit("manual");
}

#[test]
fn zz_beside_an_idle_exit_on_demand() {
    beside_an_idle_exit("on_demand");
}
