# Upgrading

mimlys never updates itself. You move to a newer release when you choose to, by the way you installed it, and you read what that release changed first. This page says how, and keeps the history of what each release asked of the people who upgraded to it.

## How to upgrade

1. **Read this page's section for the release you move to** (below), and the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md). A release says what you must read first, and what it changed that a script of yours may read.
2. **If a daemon runs (`mimlys daemon status`), stop it before you replace the files:** `mimlys daemon stop`, which lists the tasks it paused. Until step 4, run no other mimlys command, and no task in another terminal. A program that runs cannot be overwritten on every system (Linux says `Text file busy`, Windows refuses), and a copy that replaces one of the two programs and not the other leaves the mixed pair that step 3 forbids. A daemon runs the version of mimlys that started it, and a client and a daemon of different versions do not talk to each other: the command says so, naming both versions.
3. **Install the new release, the same way you installed:** the archive of the new release, checked as [Install](./install.md) says, with `mimlys` and `mimlys-worker` replaced **together**; or `cargo install mimlys --locked --force`.
4. **Check the version:**

```sh,tested,both-shells
mimlys --version
```

If you use a daemon, start it with `mimlys daemon start`, then run `mimlys task resume <task>` for each task the stop listed: nothing resumes by itself. (`mimlys daemon restart` is a stop, a start and the resumption of exactly the tasks the stop paused; with no daemon running it starts one, and from then on every command goes through that daemon, so run it only if you use a daemon.) Any client can stop any daemon, whatever their versions, because `daemon stop` is the one request that never changes, so an old daemon is never stuck for want of a client that can end it. What a daemon does is in [Running mimlys as a daemon](./running-as-a-daemon.md).

**Going back.** Your data is not changed by an upgrade until a command that writes runs. A newer release may migrate the store, and an older one then refuses it, saying so: each section below says whether the release before it can open what this one wrote, and what to remove from your configuration first. Copying the data directory while mimlys is not running is a complete backup, and the way back that never fails. How a release shows a word that a newer one wrote is in [Storage](./reference/storage.md#going-back-to-an-older-release).

## What each release asked

Each section is a release, with what to do when you move to it from the release before it. The newest comes first. Each has the same three parts: **Read first**, **If you script mimlys** and **Going back**. The [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md) has everything else each release changed.

### 0.17.1, from 0.17.0

0.17.1 changes no part that [the contract's page](./maintainers/contract.md) covers, and nothing a task does. It corrects what three things say.

**Read first.**

- **A missing worker is named.** When `mimlys-worker` is not beside `mimlys`, `mimlys status` says so for each clause: `` `mimlys-worker` is not at `<path>`: put it beside `mimlys` (Install) ``, where it printed the system's error. The tier (`core`) and what it allows are as they were. The built-in file tools never run in the worker, so they work without it; `run_script`, `run_wasm` and host tools need it, and a task that calls one of them without it halts `tool_unavailable`.
- **Two messages name the page [Your model](./model.md)** when they send you to set up a local model.
- **If you install from crates.io:** each crate now carries its license files, and `mimlys` has a README on its page.

**If you script mimlys.**

- Nothing changes: no command, field, error kind, event or exit code. Only the text of a clause's reason in `status` differs, and no script should match that text.

**Going back.**

- 0.17.0 and 0.17.1 read and write the same store and configuration, and their daemons answer each other's `daemon stop` and `daemon restart`.

### 0.17.0, from 0.16.0

0.17.0 changes no part that [the contract's page](./maintainers/contract.md) covers: the contract is 0.16.0's. It moves the program's dependencies to their current major versions, gives one rule for a defect of mimlys's own that panics, and holds a resumed task to the definitions of the external tools that it pinned.

**Read first.**

- **A defect of mimlys now ends the process, and says so.** A panic outside the few places that contain one (a model backend's or a tool provider's call, one execution in the worker, one request of a daemon) ends the command or the daemon at once: on standard error, and in a daemon's log, the panic's line, then a line saying that mimlys ended after a defect of its own and what to do. The exit code is 101. Run the next command that writes, or `mimlys daemon start`: the tasks that were running are recovered as after any end of the process (`halted` with `recovered`, or `unknown_outcome` naming an action that could not be undone).
- **What it replaces:** such a panic could leave a daemon that went on without serving any write (`storage failure: connection_poisoned`, an error that is gone), or that never ended by idleness.
- **A resumed task is held to the definitions it pinned.** Every release with external tools, through 0.16.0, showed a task that was resumed in another process (`mimlys task resume`, or any task after the daemon restarted) the server's *new* definition of a tool, and sent its calls. 0.17.0 shows a task only the tools it pinned, with the hash it pinned, whether or not a server runs at that step; a call is checked against the pin; a tool the task did not pin is not shown to it. `tool.unpinned` is written once for each tool and task, across processes, and the model is named every tool that changed.
- **If you build mimlys** (`cargo install`): the bundled SQLite is 3.55.0, and TLS is as it was (ring, the built-in Mozilla roots, HTTP/1.1; the system's trust store and the operating system's proxy settings are not read; `interpreters install` honours the proxy environment variables, and a model backend never uses a proxy, see [Configuration](./reference/configuration.md#interpreters)). `Cargo.lock` holds more crates, for a platform's certificate verifier that the program compiles and never uses; they need no C compiler. The Rust floor is unchanged (1.97).

**If you script mimlys.**

- 101 is not one of the covered exit codes (0, 1 and 2); it is what an uncontained panic gave before too. See [Command line](./reference/cli.md).
- A command that follows a task of a daemon that has ended now ends with `unavailable`, `detail.component: "daemon"`, instead of waiting.
- `tool.unpinned` is written where it was missing, and once where it was written twice. No error kind, field or event is added or removed.

**Going back.**

- **0.16.0 opens a store that 0.17.0 wrote, and writes to it.** The file's format is SQLite's, the same in both. Nothing in a store or in a configuration is new to it, and 0.16.0 knows `tool.unpinned`.
- The store's schema is unchanged (version 4), `config_version` stays 2, the worker's protocol, the daemon's frame and hello versions and the event schema (2) are unchanged, and no word is added to a store.
- 0.16.0's own `daemon restart` and `daemon stop` work on a 0.17.0 daemon, since a stop is the one request that every version answers.

### 0.16.0, from 0.15.0

0.16.0 writes the contract down (its page is [The contract](./maintainers/contract.md)), removes two things that 0.13.0 announced, tells the truth of a stop signal, and puts the engine on a line that is still supported.

**Read first.**

- **Upgrade for the engine's sake.** 0.15.0 pins Wasmtime 50.0.4, and the 50 line left security support on 2026-12-21. 0.16.0 pins 48.0.12, Wasmtime's long-term-support line (supported until 2028-08), and `mimlys status` shows that lower number: it is the supported line, not an older engine. The Security section of the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md) names the advisories; no vulnerability of 0.15.0 is closed by a fix of this release.
- **A configuration of `config_version = 1` is no longer read.** 0.13.0 to 0.15.0 read it and said it was deprecated; 0.16.0 refuses the file, whatever else it holds, with one message that names the two edits that convert it: set `config_version = 2`, and rename `[backend]` to `[backends.default]`. Run `mimlys check` on 0.15.0 first: it says whether your file is of version 1.
- **A task that a release before 0.16 left half written** is told as such, with its way out: a task waiting for a decision that was already made (`task show` prints one line, and `approve` and `reject` say `state`), and a task with no base snapshot (`promote`, `rollback` and a fork say so). `mimlys task cancel <id>`, then `mimlys task delete <id>`, remove either. A task made or ended by 0.16.0 is never left so: a transition and its events are one write, and so is a creation. A creation that is killed before it is recorded leaves a copy of your project that `mimlys task prune` lists (see [Storage](./reference/storage.md#reclaiming-space)).
- **If you write Rust against the crates:** every public item of the six crates is hidden from their documentation and is not covered by semantic versioning, and the crates depend on each other at exactly their own version. The crates are the program's parts, not a library; the policy is on [the contract's page](./maintainers/contract.md).

**If you script mimlys.**

- `status --json` no longer has `backend` (read `backends`; the entry named `default` is first).
- **A second stop signal under `--json` now writes a document** of the error kind `interrupted` where it wrote nothing; `detail.request` is the id the request was sent under, so that `mimlys events` can tell you whether it took effect.
- `task prune` stops at the first signal: the deletion in flight finishes, no other is sent, and it exits 1 with its report and `interrupted`.
- New, and additive: `conflict`'s `detail.with` (the other task that holds what was asked); `approve` and `reject` take `--approval ID` and `--plan VERSION` and refuse, as `state`, a decision for a request that is no longer pending; the events `task.model_changed` and `question.withdrawn`; the question status `withdrawn`; the approval reason `task_cancelled`. A reader that matches every value of those vocabularies meets the new words from 0.16.0 on.

**Going back.** 0.15.0 opens a store that 0.16.0 wrote, reads all of it, and in every case tried did no damage and did not crash; its reads left the store as it was. The store's schema is unchanged (version 4), `config_version` stays 2 (and 1 is gone), the worker's protocol and the daemon's frame and hello versions are unchanged, and the event schema stays 2 with two events added. Four things to know first:

1. **Delete what you no longer need with 0.16.0, before you go back.** Four words are new in a store: the events `task.model_changed` and `question.withdrawn`, the question status `withdrawn`, and the approval's reason `task_cancelled`. 0.15.0 shows each as `(unknown to this release)` and goes on, but it will not delete, prune or cancel a task that holds one: `error (state): … which is unknown to this release: the release of mimlys that wrote it is needed`. A task whose model changed under its backend's name, and a task that you cancelled while it waited for an answer or an approval, hold one.
2. **A daemon running.** 0.15.0 and a 0.16.0 daemon do not talk to each other: `status` says that the daemon runs 0.16.0 and what to do (`run`, `approve`, `task pause` and `daemon status` fail with "this mimlys is 0.15.0 and the daemon runs 0.16.0; they do not talk to each other: run `mimlys daemon restart` …"), and 0.15.0's own `daemon restart` and `daemon stop` work on the 0.16.0 daemon.
3. **A configuration that `mimlys init` wrote** loads in 0.15.0 as it is, whatever engine you named.
4. **A task that a release before 0.16 left half written** is told by 0.15.0 as before (`approval not found`, `base snapshot not found`); the one-line account and the way out in 0.16.0 (cancel, then delete) are 0.16's.

### 0.15.0, from 0.14.0

0.15.0 is about the first hour: ready-made archives (see [Install](./install.md)), `mimlys demo` (a task shown with no model), `mimlys init` (a first configuration for your model), a `status` that opens with whether a task can run now, and this book.

**Read first.**

- **Upgrade for the engine's sake.** 0.14.0 pins a Wasmtime with two critical advisories (RUSTSEC-2026-0634 and -0637). The worker's confinement contained them, as the Security section of the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md) says; 0.15.0 has the fixed Wasmtime. No vulnerability of 0.14.0 in mimlys's own code is fixed in 0.15.0.
- **`recovery.auto_resume` is honoured at a daemon's start only.** If you set it and use no daemon, a command that finds a task left `running` now halts it `recovered`, and you resume it with `mimlys task resume`; 0.14.0 set it `running` again, with nothing to drive it, and refused every later task with a conflict. In a daemon, 0.14.0 never drove such a task either: it held the place for the daemon's life, and every task after it waited. A daemon of 0.15.0 drives each such task at its start.
- **A decision waits for the place.** In 0.14.0, `approve`, `reject`, `answer`, and a `grant` or `revoke` that sets a task running, set a second task running beside the one that runs, and `daemon status` showed two or three running. In 0.15.0 the decision is recorded at once and the task waits in line behind the one that runs, as a `resume` does: `task <id>: queued behind task <id>, running since …`. With the place free nothing changes.
- **A task that waits in line with no step in flight can be paused.** `task pause` pauses it at once and takes it out of the line, and `daemon stop` lists it among the paused tasks, so that `daemon restart` resumes it. In 0.14.0 it was left `running` in line, and recovered again by the next start.
- **A stalled task holds no place.** A task whose step failed is `running` in the store; in 0.14.0 it held the one place, and every task you started after it waited behind it. In 0.15.0 the next task in line starts. `daemon status`, `daemon stop`, `daemon restart`, `task show` and `task list` name such a task.
- **The approval card's `[r]eject` follows the profile's `on_reject`.** Under the default, `continue`, the model proposes again, as before; under `halt` the task halts.
- **`status` opens with `ready:` and `next:`.**

**If you script mimlys.**

- **If you read `kind`:** `internal` now means a defect of mimlys and nothing else. What said `internal` and was a refusal, a missing setting or a daemon that cannot be used now says `invalid_request`, `unavailable` (with `detail.component: "daemon"` for a daemon) or `denied`; the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md) lists each. The exit code is still 1.
- In `status --json`, `ready`, `reason` and `next` are new, and every other field is as it was.
- `daemon status`, `daemon stop`, `daemon restart`, `task show` and `task list` name a stalled task; `--json` adds `stalled`.
- `daemon status --json` of a daemon that holds the store and does not answer (one that is starting or ending) says `running: true` with `answers: false` and `state: "starting_or_ending"`; `answers` is absent when the daemon answers, so a script that takes `running: true` to mean that the daemon serves reads `answers` too.
- A command whose daemon goes away under it fails `unavailable`, `detail.component: "daemon"`, with `detail.reason` `not_sent` (nothing was done) or `answer_lost` (it may have taken effect).
- The `conflict` of a second running task names the task that holds the place: `task <id> is running, and mimlys runs 1 at a time (LIM-X1): …`, where it said `1 task(s) already running, …`.

**Going back.** 0.14.0 opens a store that 0.15.0 wrote, reads all of it, and in every case tried did no damage. The store's schema is unchanged (version 4), `config_version` stays 2, and the event and action schemas, the worker's protocol and the daemon's frame version are unchanged. Three things to do first:

1. **A task halted because its profile is no longer in your configuration.** 0.15.0 halted it `policy` and said "nothing was sent: the task's profile ... is not in the configuration". 0.14.0 shows it as `halted` with `halt_detail.rule ... (unknown to this release)` and will not act on it: `task resume`, `task cancel`, `task pause` and `task delete` answer `error (state): task holds halt_detail.rule ... which is unknown to this release: the release of mimlys that wrote it is needed`. **Put the profile back in your configuration, and resume, cancel or delete the task with 0.15.0, before you go back.** Every other task and every new run work in 0.14.0.
2. **A daemon running.** 0.14.0 and a 0.15.0 daemon do not talk to each other: `status` still reads the store and says "this mimlys is 0.14.0 and the daemon runs 0.15.0; they do not talk to each other: run `mimlys daemon restart` to restart it under this version", and `run`, `task pause`, `daemon status` and `daemon start` fail with that sentence. **Stop the daemon with 0.15.0's `mimlys daemon stop` first:** it names a task whose step failed, which 0.14.0's does not (such a task stays `running` and is recovered by the next command that writes).
   - 0.14.0's own `daemon stop` and `daemon restart` do work on a 0.15.0 daemon, in 0.14.0's words (`the daemon (pid N) stopped` and `paused task ... at its boundary`).
   - `daemon restart` then starts a 0.14.0 daemon, which 0.15.0 in turn asks you to restart.
3. **`recovery.auto_resume = true` and no daemon.** Set it to `false` before you go back. Otherwise 0.14.0 resumes a task it recovers and nothing drives it: the task sits `running`, and every later `run` or `task resume` fails with a conflict (`1 task(s) already running; LIM-X1 allows 1`).

Also: **a configuration that `mimlys init` wrote loads in 0.14.0**, as it is. **A `demo/` folder in your data directory** (a demo you kept, or one that was stopped) is ignored by 0.14.0, which does not list it, count it or refuse because of it; remove `demo/` by hand when you want the space.

### 0.14.0, from 0.13.0

0.14.0 adds the local daemon, **opt-in: nothing changes until you start one** (`mimlys daemon start`, or `[runtime] serve = "on_demand"`). Without one every command runs embedded as before. With one running, it holds the store and runs every client's tasks, so that a task can be followed, approved, answered or cancelled from any terminal, `--detach` returns once the task runs, and a second task waits in a line that says what it waits behind. It is the same on Linux, macOS and Windows (a Unix socket, a named pipe); see [Running mimlys as a daemon](./running-as-a-daemon.md).

**In short,** 0.14.0 is also the release that holds all of these together:

- the deterministic core, the sandbox and the transactional workspace;
- a local model behind any OpenAI-compatible server (llama-server, Ollama);
- external tools over the Model Context Protocol, with [rypsok](https://github.com/nabbisen/rypsok) as the first server;
- declared host tools under the platform's confinement: on Linux Landlock, seccomp and tree termination, with `cargo test` as the demonstration; on Windows an AppContainer and a Job Object, verified by the clause suite, where `cargo` itself cannot run (current Windows refuses an AppContainer the `NUL` device that cargo's child processes open: see [Host tools](./reference/host-tools.md)); on macOS a Seatbelt profile that the worker applies to itself, with every mandatory clause enforced and no clause to accept, and `cargo test` as the demonstration.

**Read first.**

- **Closing the terminal of an embedded command now pauses its task, as Ctrl-C does.** It ended the process before, and the next command recovered the task `halted`. On Windows the console's close is the same signal, but Windows ends the process a few seconds after it, and a step that has not ended by then leaves the task `running` to be recovered as before.
- **A wait in a daemon's line is recorded** (`task.line_changed`) and counted (`line_wait_ms`, `line_waits` in `metrics`).
- **The daemon is a new local surface** (THR-39 in the [threat register](./maintainers/threat-register.md)): only your account reaches it, both ends check each other, the daemon refuses its own tree, and a changed configuration or secret is refused. The residual is in the Security section of the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md), which also says that no vulnerability of 0.13.0 is fixed in 0.14.0.

**If you script mimlys.**

- Events carry `request_id`, and `workspace.promotion_failed` carries `error_kind` and `error_detail`.
- `status` lists the tasks that have not started and says the mode in force; `task.line_changed` and `daemon.refused` are new events.

**Going back.**

- **0.13.0 opens a store that 0.14.0 wrote.** The store's schema is unchanged (version 4). 0.13.0 shows `task.line_changed` and `daemon.refused` by name, marked `(unknown to this release)`, counts them in `metrics` under their names, and does not show the fields that 0.14.0 added to other events (`request_id`, `error_kind`, `error_detail`). Checked with the real 0.13.0 binary.
- **Stop the daemon first.** With 0.14.0, `mimlys daemon stop`: 0.13.0 has no such command, and while a daemon holds the store a 0.13.0 command that writes is refused, naming the daemon.
- **Remove `daemon_idle` and `serve` from your configuration,** the two keys that 0.14.0 added (`config_version` stays 2). 0.13.0 refuses them as unknown.

### 0.13.0, from 0.12.0

0.13.0 adds adaptive effort, part one. New: `--effort quick|standard|deep` (a budget and a backend for each level; `deep` is the larger model you name, refused until `[effort.deep]` is configured), several backends, `mimlys model probe` (whether a model acts on this machine, never whether it finishes), `--plan-first` (a plan you approve before anything acts) with `approve --note`, and what a task cost in `task show`. Commands of 0.13 show a word that a later release wrote by its name and go on, instead of failing.

**Read first.**

- **The configuration is `config_version = 2`,** with `[backends.<name>]` for `[backend]`. A version-1 file loaded and ran as before through 0.15; 0.16.0 refuses it, naming the two edits (`config_version = 2`, and `[backend]` renamed `[backends.default]`).
- **A backend whose URL is not on this machine must be declared `locality = "remote"`,** with `policy.remote_backend_allowed` and a profile with `external = true` for a task to use it. A 0.12.0 file that declared a LAN address `local` stops loading, and says which backend and which host.
- **A backend's redirect is no longer followed,** and a task's backend is checked against its profile at every start, not only at its creation. No vulnerability of 0.12.0 is fixed in 0.13.0: these checks are hardening (the rule is REQ-SEC-010 in the [requirements](./maintainers/requirements.md); see the Security section of the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md)).
- **`run` and `task new` no longer create a task whose backend does not answer.** 0.12.0 created it and halted it.

**If you script mimlys.**

- A script that expected a halted task after `run` against a stopped engine gets a refusal (exit code 1) and no task.
- `status --json`'s `backend` is deprecated: read `backends`. `check --json` gives `config.backends.default` where it had `config.backend`.
- `task show` prints a plan with when it was made (`plan      version 2, made 2026-11-23T…`); a script that reads that line should read `--json` (`plan.version`).

**Going back.**

- **0.12.0 can open a store that 0.13.0 wrote, as long as no task waits for its plan.** The store's schema is unchanged (version 4). A task that waits for its plan (`wait_kind: plan`) makes 0.12.0's `status`, `task show`, `events` and every command that writes fail, and `events` of a task that went through a plan wait fails in 0.12.0 even when it is over. **Decide or cancel every plan wait with 0.13 before you go back.**
- **0.12.0 fails at a word of 0.13 that it does not know,** as 0.11.1's `events` stopped at `storage failure: deserialize` on 0.12's `task.admission_changed`: the wait kind `plan`, and the events `plan.approval_requested` and `plan.approval_decided`. A store with no task that waits or waited for a plan is read whole.
- **0.12.0 refuses a version-2 configuration:** it reads version 1 only.
- 0.13.0 is the first release that shows a word a later release wrote by its name and goes on (see [Storage](./reference/storage.md#going-back-to-an-older-release)): to read a store that a newer release wrote, use 0.13 or later.

### 0.12.0, from 0.11.1

0.12.0 keeps the whole of what a tool returned or printed, and `mimlys task output` shows it. It also bounds several runtimes of yours on one machine, and fixes a defect of 0.11.1 and earlier: a tool that printed more than about 600 KB ended the worker and its execution.

**Read first.**

- **All your runtimes together run at most two executions at once** (`admission_slots`), and send one request at a time to a model engine (`max_in_flight`). A task that waits says `waiting` and why, and `mimlys status` lists who runs and who waits.
- **A host tool's tree is held to half the cores where the system allows** (`cpu_share`; on Linux in practice it is not, and the book shows how to bound the runtime with `systemd-run`).
- **A task that ran before 0.12 has no stored whole copy of what its tools printed,** and `task output` says so ("no whole copy … was kept"); a task that runs under 0.12.0 keeps it.
- **A configuration with `[sandbox] output_bytes` above 16 MiB no longer loads.**
- No vulnerability of 0.11.1 is fixed in 0.12.0 (see the Security section of the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md)).

**If you script mimlys.** All new, and additive:

- `task output --json`, with `attempts`, `capture_cut`, `captured_bytes` and `copy_cut`;
- `waiting`, in the JSON of a `running` task that waits;
- in `status --json`, a `machine` section and the host tool's `cpu`; in `metrics`, the waits for a slot and for the engine;
- every error of the kind `unavailable` carries `detail.component`.

**Going back.**

- **0.11.1 can open a store that 0.12.0 wrote.** The store's schema is unchanged (version 4). The exception: its `events` command cannot read a task that waited for a slot (`storage failure: deserialize`).
- **0.11.1 refuses a configuration that sets the new keys:** remove `admission_slots`, `max_in_flight` and `cpu_share`.
- **The worker's protocol is version 2:** a worker of another build does not start with this runtime, which matters only if you run a worker binary of another build.

### 0.11.0, from 0.10.0

0.11.0 closes the two residuals that 0.10.0 stated (on Windows a host tool of one task could read and change another task's tree, and on macOS a host tool could outlive its worker) and the audit's smaller findings; see the Security section of the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md). 0.11.1 is a patch of 0.11.0 for the WebAssembly engine alone: nothing else changes.

**Read first.**

- **Until you upgrade, do not grant host tools to tasks running code you do not trust** (on Windows, not beside tasks you do).
- **On Windows the first start of 0.11.0 moves the installation's permissions once** and can take a while on a large data directory; `status` says so meanwhile.
- **A configuration whose host tool reads the data directory, or a path that covers it, no longer loads.** Declare the toolchain's own folders instead (`~/.cargo/bin`, `~/.rustup`).
- **`read_file`'s `max_chars` is at most 8 000.**
- **0.11.0 removes the workspace of a refused creation itself.** One that an earlier release left is listed by `mimlys task prune` as `no task: left by a refused creation`, with what it holds, and removed under the same confirmation.

**If you script mimlys.** New fields, all additive: `status --json` has `outside_sweep_unavailable` (macOS, only when it applies) and `permissions_migration_pending` (Windows, only when true); `task prune --json` has `left`, `no_task`, `no_task_removed` and `no_task_left`; `task show --json` has `rollback_failed` and `unreadable_kind`.

**Going back.**

- **0.10.0 opens a store that 0.11.0 wrote.** The store's schema is unchanged (version 4); the records that 0.11.0 adds are optional fields that 0.10.0 ignores. Checked on Linux with the scripted backend.
- **On Windows, keep a copy of the data directory if you may go back:** 0.11.0's first start changes permissions that 0.10.0 does not know.

### 0.10.0, from 0.9.0

0.10.0 changed the store's schema to 4.

**Read first.**

- The store's schema becomes 4 the first time 0.10.0 opens it to write.
- **If you use external tools:** a server's `startup_ms` bounds its start and also a whole listing of its tools.
- **If you declare host tools:** an `arg_pattern` that names `/` or `\.`, or an `allowed_args` literal that names a path, no longer lets the model pass paths without saying so. `mimlys check`, and every command that loads the configuration, refuses such a declaration with the key, the reason and the remedy: add `allow_paths = true` to that tool, or write a pattern without `/` and `\.`. A host tool whose command, after its links, lies outside its `read_paths` is refused when the configuration loads, naming the directory to declare (for example `~/.cargo/bin` for `cargo`).

**If you script mimlys.** `mimlys rollback <task> --promotion` asks before it restores: a script passes `--yes`.

**Going back.** 0.9.0 refuses a store that 0.10.0 or later has opened.
