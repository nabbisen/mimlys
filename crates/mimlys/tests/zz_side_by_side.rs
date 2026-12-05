//! Throwaway (handoff 018g-4, item 1): "four commands beside `daemon stop`, `on_demand`", at
//! `main` and at the head, round by round in turn on one machine. Not part of the product.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

mod common;

#[derive(Clone)]
struct Code {
    name: &'static str,
    bin: PathBuf,
    worker: PathBuf,
}

struct World {
    code: Code,
    registry: common::Registry,
    data: tempfile::TempDir,
    config: PathBuf,
}

struct Done {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    began: u128,
    ended: u128,
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

fn unique() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}

impl World {
    fn new(code: &Code) -> Self {
        let data = tempfile::tempdir().unwrap();
        let script = data.path().join("script.json");
        std::fs::write(&script, r#"[{"decision": "complete", "summary": "done"}]"#).unwrap();
        let config = data.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "config_version = 1\n[runtime]\ndata_dir = {:?}\nserve = \"on_demand\"\n[backend]\nkind = \"fake\"\nscript = {:?}\n",
                data.path().join("data").to_string_lossy(),
                script.to_string_lossy(),
            ),
        )
        .unwrap();
        Self {
            code: code.clone(),
            registry: common::Registry::new(),
            data,
            config,
        }
    }

    fn scope(&self) -> String {
        let scope = self.data.path().join(format!("s{}", unique()));
        std::fs::create_dir_all(&scope).unwrap();
        scope.to_string_lossy().into_owned()
    }

    fn run(&self, args: &[&str]) -> Done {
        let out = self.data.path().join(format!("o-{}", unique()));
        let err = self.data.path().join(format!("e-{}", unique()));
        let mut cmd = Command::new(&self.code.bin);
        cmd.arg("--config")
            .arg(&self.config)
            .args(args)
            .env("MIMLYS_RUN_DIR", self.registry.path())
            .env("MIMLYS_CONFIG", "")
            .env("MIMLYS_WORKER_BIN", &self.code.worker)
            .stdin(Stdio::null())
            .stdout(std::fs::File::create(&out).unwrap())
            .stderr(std::fs::File::create(&err).unwrap());
        let began = now_ms();
        let mut child = cmd.spawn().unwrap();
        let start = Instant::now();
        let code = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status.code();
            }
            if start.elapsed() > Duration::from_secs(180) {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        let read = |p: &Path| {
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
            began,
            ended: now_ms(),
        }
    }

    fn free(&self) -> bool {
        mimlys_persist::lock_state(&self.data.path().join("data"))
            == mimlys_persist::LockState::Free
    }

    fn quiet(&self) -> bool {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(60) {
            let _ = self.run(&["daemon", "stop"]);
            std::thread::sleep(Duration::from_millis(100));
            if self.free() {
                return true;
            }
        }
        false
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.data.path().join("data/logs/daemon.log")).unwrap_or_default()
    }
}

/// What kind of failure a command ended with.
fn kind(done: &Done) -> &'static str {
    let text = format!("{}{}", done.stdout, done.stderr);
    if text.contains(r#""answer_lost""#) {
        "answer_lost"
    } else if text.contains(r#""not_sent""#) {
        "not_sent"
    } else if text.contains("did not start") {
        if text.contains("ended with code 0") {
            "did not start: its process ended with code 0"
        } else {
            "did not start: other"
        }
    } else if text.contains("the connection was made again once and failed") {
        "the daemon does not answer; the connection was made again once and failed"
    } else if text.contains("is stopping and takes no new request") {
        "the daemon is stopping and takes no new request"
    } else if text.contains("did not greet") {
        "did not greet"
    } else if text.contains("is in use by") {
        "the store is in use"
    } else if done.code.is_none() {
        "hung"
    } else {
        "other"
    }
}

#[derive(Default)]
struct Sum {
    rounds: usize,
    setup_failed: usize,
    commands: usize,
    ok: usize,
    rounds_more: usize,
    rounds_fewer: usize,
    not_quiet: usize,
    twice: usize,
    ok_without_task: usize,
    stop_failed: usize,
    /// kind -> (failed commands, of them those whose task was made).
    kinds: BTreeMap<&'static str, (usize, usize)>,
}

impl Sum {
    fn add(&mut self, other: &Sum) {
        self.rounds += other.rounds;
        self.setup_failed += other.setup_failed;
        self.commands += other.commands;
        self.ok += other.ok;
        self.rounds_more += other.rounds_more;
        self.rounds_fewer += other.rounds_fewer;
        self.not_quiet += other.not_quiet;
        self.twice += other.twice;
        self.ok_without_task += other.ok_without_task;
        self.stop_failed += other.stop_failed;
        for (kind, (n, made)) in &other.kinds {
            let entry = self.kinds.entry(kind).or_default();
            entry.0 += n;
            entry.1 += made;
        }
    }

    fn print(&self, head: &str) {
        println!(
            "{head}: rounds {}, commands {}, succeeded {}, failed {}, rounds with more tasks than successes {}, with fewer {}, a task made twice {}, success without a task {}, `daemon stop` failed {}, store stayed held {}, setup failed {}",
            self.rounds,
            self.commands,
            self.ok,
            self.commands - self.ok,
            self.rounds_more,
            self.rounds_fewer,
            self.twice,
            self.ok_without_task,
            self.stop_failed,
            self.not_quiet,
            self.setup_failed,
        );
        for (kind, (n, made)) in &self.kinds {
            println!("{head}:     {n:5} failed, {made:5} of them with their task made: {kind}");
        }
    }
}

fn round(code: &Code, round: usize, sum: &mut Sum, samples: &mut usize) {
    let world = World::new(code);
    if world.run(&["daemon", "start"]).code != Some(0) {
        sum.setup_failed += 1;
        let _ = world.quiet();
        return;
    }
    let (results, stop) = std::thread::scope(|s| {
        let stop = {
            let world = &world;
            s.spawn(move || world.run(&["daemon", "stop"]))
        };
        let handles: Vec<_> = (0..4u64)
            .map(|n| {
                let world = &world;
                let scope = world.scope();
                let delay = (round as u64 * 7 + n * 11) % 45;
                s.spawn(move || {
                    std::thread::sleep(Duration::from_millis(delay));
                    let goal = format!("goal-{n}");
                    let done =
                        world.run(&["--json", "task", "new", "--hold", &goal, "--scope", &scope]);
                    (goal, delay, done)
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        (results, stop.join().unwrap())
    });
    if !world.quiet() {
        sum.not_quiet += 1;
    }
    let listed = world.run(&["--json", "task", "list"]);
    let tasks: Vec<serde_json::Value> =
        serde_json::from_str(listed.stdout.trim()).unwrap_or_else(|_| {
            panic!(
                "task list: {:?} {} {}",
                listed.code, listed.stdout, listed.stderr
            )
        });
    let made = |goal: &str| tasks.iter().filter(|t| t["goal"] == goal).count();
    sum.rounds += 1;
    if stop.code != Some(0) {
        sum.stop_failed += 1;
    }
    let mut succeeded = 0;
    for (goal, _, done) in &results {
        sum.commands += 1;
        let count = made(goal);
        if count > 1 {
            sum.twice += 1;
        }
        if done.code == Some(0) {
            sum.ok += 1;
            succeeded += 1;
            if count == 0 {
                sum.ok_without_task += 1;
            }
        } else {
            let entry = sum.kinds.entry(kind(done)).or_default();
            entry.0 += 1;
            entry.1 += usize::from(count > 0);
        }
    }
    if tasks.len() < succeeded {
        sum.rounds_fewer += 1;
    }
    if tasks.len() > succeeded {
        sum.rounds_more += 1;
        if *samples < 3 {
            *samples += 1;
            let zero = results.iter().map(|(_, _, d)| d.began).min().unwrap_or(0);
            let zero = zero.min(stop.began);
            println!(
                "\n----- SAMPLE {samples} of {}: round {round}, {} tasks, {succeeded} successes",
                code.name,
                tasks.len()
            );
            println!(
                "t0 = {zero} ms since the epoch; `daemon stop` +{}..+{} exit {:?}\n{}{}",
                stop.began - zero,
                stop.ended - zero,
                stop.code,
                stop.stdout,
                stop.stderr
            );
            for (goal, delay, done) in &results {
                println!(
                    "{goal} (delay {delay} ms) +{}..+{} exit {:?}, task made {}\n  stdout: {}\n  stderr: {}",
                    done.began - zero,
                    done.ended - zero,
                    done.code,
                    made(goal),
                    done.stdout.trim(),
                    done.stderr.trim()
                );
            }
            println!("task list: {}", listed.stdout.trim());
            for line in world.log().lines() {
                println!("log: {line}");
            }
            println!("----- end of sample\n");
        }
    }
}

fn number(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[test]
fn zz_side_by_side() {
    let main = Code {
        name: "main",
        bin: std::env::var_os("ZZ_MAIN_BIN").expect("ZZ_MAIN_BIN").into(),
        worker: std::env::var_os("ZZ_MAIN_WORKER")
            .expect("ZZ_MAIN_WORKER")
            .into(),
    };
    let head = Code {
        name: "head",
        bin: env!("CARGO_BIN_EXE_mimlys").into(),
        worker: env!("CARGO_BIN_EXE_mimlys-worker").into(),
    };
    let blocks = number("ZZ_BLOCKS", 5);
    let rounds = number("ZZ_ROUNDS", 100);
    let mut totals = [Sum::default(), Sum::default()];
    let mut samples = [0usize, 0];
    let mut series: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    for block in 0..blocks {
        let mut sums = [Sum::default(), Sum::default()];
        for r in 0..rounds {
            // In turn, and which goes first changes from round to round.
            let order = if (block + r) % 2 == 0 { [0, 1] } else { [1, 0] };
            for which in order {
                let code = if which == 0 { &main } else { &head };
                round(code, r, &mut sums[which], &mut samples[which]);
            }
        }
        for (which, name) in ["main", "head"].iter().enumerate() {
            sums[which].print(&format!("BLOCK {block} {name}"));
            series[which].push(sums[which].rounds_more);
            totals[which].add(&sums[which]);
        }
    }
    for (which, name) in ["main", "head"].iter().enumerate() {
        totals[which].print(&format!("TOTAL {name}"));
        println!(
            "SERIES {name}: rounds with more tasks than successes, per block of {rounds}: {:?}",
            series[which]
        );
    }
}
