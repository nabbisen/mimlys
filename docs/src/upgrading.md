# Upgrading

mimlys never updates itself. You move to a newer release when you choose to, by the way you installed it, and you read what that release changed first. This page says how, and keeps the history of what each release asked of the people who upgraded to it.

## How to upgrade

1. **Read this page's section for the release you move to** (below), and the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md). A release says what you must read first, and what it changed that a script of yours may read.
2. **If a daemon runs, you will restart it at the end** (step 4). A client and a daemon of different versions do not talk to each other, and the command says so, naming both.
3. **Install the new release, the same way you installed:** the archive of the new release, checked as [Install](./install.md) says, with `mimlys` and `mimlys-worker` replaced **together**; or `cargo install mimlys --locked --force`.
4. **Check the version, and restart the daemon if you use one:**

```sh,tested,both-shells
mimlys --version
mimlys daemon restart
```

`daemon restart` is a stop, a start and the resumption of exactly the tasks the stop paused; with no daemon running it just starts one, which is harmless.

**Going back.** Your data is not changed by an upgrade until a command that writes runs. A newer release may migrate the store, and an older one then refuses it, saying so: each section below says whether the release before it can open what this one wrote, and what to remove from your configuration first. Copying the data directory while mimlys is not running is a complete backup, and the way back that never fails.

## What each release asked

The sections are from the release notes as they stood in this book's README until 0.15; the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md) has the rest.

### Upgrading from 0.16.0

0.17.0 changes no part that the contract's page covers: the contract is 0.16.0's. It moves the program's dependencies to their current major versions, and gives one rule for a defect of mimlys's own that panics. **Read first:**

- **A defect of mimlys now ends the process, and says so.** A panic outside the few places that contain one (a model backend's or a tool provider's call, one execution in the worker, one request of a daemon) ends the command or the daemon at once: on standard error, and in a daemon's log, the panic's line, then a line saying that mimlys ended after a defect of its own and what to do. The exit code is 101. Run the next command, or `mimlys daemon start`: the tasks that were running are recovered, `halted` with `recovered`, as after any end of the process. Before, such a panic could leave a daemon that went on without serving any write (`storage failure: connection_poisoned`, an error that is gone), or that never ended by idleness.
- **If you script mimlys:** 101 is not one of the covered exit codes (0, 1 and 2); it is what an uncontained panic gave before too. A command that follows a task of a daemon that has ended now ends with `unavailable`, `detail.component: "daemon"`, instead of waiting. No error kind, field or event is added or removed.
- **If you build mimlys** (`cargo install`): the bundled SQLite is 3.55.0, and TLS is as it was (ring, the built-in Mozilla roots, HTTP/1.1; the system's trust store and proxy settings are not read). `Cargo.lock` holds more crates, for a platform's certificate verifier that the program compiles and never uses; they need no C compiler. The Rust floor is unchanged (1.97).

The store's schema is unchanged (version 4), `config_version` stays 2, the worker's protocol, the daemon's frame and hello versions and the event schema (2) are unchanged, and no word is added to a store. A client and a daemon of different releases still refuse each other, so **restart your daemon after you upgrade** (`mimlys daemon restart`).

**Before going back to 0.16.0.** 0.16.0 opens a store that 0.17.0 wrote, and writes to it: the file's format is SQLite's, the same in both. Nothing in a store or in a configuration is new to it. 0.16.0's own `daemon restart` and `daemon stop` work on a 0.17.0 daemon, since a stop is the one request that every version answers.

### Upgrading from 0.15.0

0.16.0 is the release that prepares 1.0.0: it writes the contract down (its page is in the maintainers' part of this book), removes two things 0.13.0 announced, tells the truth of a stop signal, and puts the engine on a line that is still supported. **Read first:**

- **Upgrade for the engine's sake.** 0.15.0 pins Wasmtime 50.0.4, and the 50 line left security support on 2026-12-21. 0.16.0 pins 48.0.12, Wasmtime's long-term-support line (supported until 2028-08), and `mimlys status` shows that lower number: it is the supported line, not an older engine. The Security section of the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md) names the advisories; no vulnerability of 0.15.0 is closed by a fix of this release.
- **A configuration of `config_version = 1` is no longer read.** 0.13.0 to 0.15.0 read it and said it was deprecated; 0.16.0 refuses the file, whatever else it holds, with one message that names the two edits that convert it: set `config_version = 2`, and rename `[backend]` to `[backends.default]`. Run `mimlys check` on 0.15.0 first: it says whether your file is of version 1.
- **If you script mimlys:** `status --json` no longer has `backend` (read `backends`; the entry named `default` is first). **A second stop signal under `--json` now writes a document** of the error kind `interrupted` where it wrote nothing; `detail.request` is the id the request was sent under, so that `mimlys events` can tell you whether it took effect. `task prune` stops at the first signal: the deletion in flight finishes, no other is sent, and it exits 1 with its report and `interrupted`. New, and additive: `conflict`'s `detail.with` (the other task that holds what was asked), `approve` and `reject` take `--approval ID` and `--plan VERSION` and refuse, as `state`, a decision for a request that is no longer pending, the events `task.model_changed` and `question.withdrawn`, the question status `withdrawn` and the approval reason `task_cancelled`. A reader that matches every value of those vocabularies meets the new words from 0.16.0 on.
- **If you write Rust against the crates:** every public item of the six crates is hidden from their documentation and is not covered by semantic versioning, and the crates depend on each other at exactly their own version. The crates are the program's parts, not a library; the policy is in the maintainers' contract page.
- **A task that a release before 0.16 left half written** is told as such, with its way out: a task waiting for a decision that was already made (`task show` prints one line, and `approve` and `reject` say `state`), and a task with no base snapshot (`promote`, `rollback` and a fork say so). `mimlys task cancel <id>`, then `mimlys task delete <id>`, remove either. A task made or ended by 0.16.0 is never left so: a transition and its events are one write, and so is a creation.

The store's schema is unchanged (version 4), `config_version` stays 2 (and 1 is gone), and the worker's protocol and the daemon's frame and hello versions are unchanged; the event schema stays 2 with two events added. A client and a daemon of different releases still refuse each other, so **restart your daemon after you upgrade** (`mimlys daemon restart`).

**Before going back to 0.15.0.** 0.15.0 opens a store that 0.16.0 wrote, reads all of it, and in every case tried did no damage and did not crash; its reads left the store as it was. Four things to know first:

1. **Delete what you no longer need with 0.16.0, before you go back.** Four words are new in a store: the events `task.model_changed` and `question.withdrawn`, the question status `withdrawn`, and the approval's reason `task_cancelled`. 0.15.0 shows each as `(unknown to this release)` and goes on, but it will not delete, prune or cancel a task that holds one: `error (state): … which is unknown to this release: the release of mimlys that wrote it is needed`. A task whose model changed under its backend's name, and a task that you cancelled while it waited for an answer or an approval, hold one.
2. **A daemon running.** 0.15.0 and a 0.16.0 daemon do not talk to each other: `status` says that the daemon runs 0.16.0 and what to do (`run`, `approve`, `task pause` and `daemon status` fail with "this mimlys is 0.15.0 and the daemon runs 0.16.0; they do not talk to each other: run `mimlys daemon restart` …"), and 0.15.0's own `daemon restart` and `daemon stop` work on the 0.16.0 daemon.
3. **A configuration that `mimlys init` wrote** loads in 0.15.0 as it is, whatever engine you named.
4. **A task that a release before 0.16 left half written** is told by 0.15.0 as before (`approval not found`, `base snapshot not found`); the one-line account and the way out in 0.16.0 (cancel, then delete) are 0.16's.


### Upgrading from 0.14.0

0.15.0 is about the first hour: ready-made archives (see [Install](./install.md)), `mimlys demo` (a task shown with no model), `mimlys init` (a first configuration for your model), a `status` that opens with whether a task can run now, and this book. **Read first:**

- **Upgrade for the engine's sake.** 0.14.0 pins a Wasmtime with two critical advisories (RUSTSEC-2026-0634 and -0637). The worker's confinement contained them, as the Security section of the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md) says; 0.15.0 has the fixed Wasmtime. No vulnerability of 0.14.0 in mimlys's own code is fixed in 0.15.0.
- **`recovery.auto_resume` is honoured at a daemon's start only.** If you set it and use no daemon, a command that finds a task left `running` now halts it `recovered`, and you resume it with `mimlys task resume`; 0.14.0 set it `running` again, with nothing to drive it, and refused every later task with a conflict.
- **If you script mimlys and read `kind`:** `internal` now means a defect of mimlys and nothing else. What said `internal` and was a refusal, a missing setting or a daemon that cannot be used now says `invalid_request`, `unavailable` (with `detail.component: "daemon"` for a daemon) or `denied`; the [changelog](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md) lists each. The exit code is still 1.
- **The approval card's `[r]eject` follows the profile's `on_reject`.** Under the default, `continue`, the model proposes again, as before; under `halt` the task halts.
- **`status` opens with `ready:` and `next:`.** In `--json`, `ready`, `reason` and `next` are new, and every other field is as it was. `daemon status`, `daemon stop`, `daemon restart`, `task show` and `task list` now name a task whose step failed (a "stalled" task); `--json` adds `stalled`.

The store's schema is unchanged (version 4), `config_version` stays 2, and the event and action schemas, the worker's protocol and the daemon's frame version are unchanged. A client and a daemon of different releases still refuse each other, so **restart your daemon after you upgrade** (`mimlys daemon restart`).

**Before going back to 0.14.0.** 0.14.0 opens a store that 0.15.0 wrote, reads all of it, and in every case tried did no damage. Three things to do first:

1. **A task halted because its profile is no longer in your configuration.** 0.15.0 halted it `policy` and said "nothing was sent: the task's profile ... is not in the configuration". 0.14.0 shows it as `halted` with `halt_detail.rule ... (unknown to this release)` and will not act on it: `task resume`, `task cancel`, `task pause` and `task delete` answer `error (state): task holds halt_detail.rule ... which is unknown to this release: the release of mimlys that wrote it is needed`. **Put the profile back in your configuration, and resume, cancel or delete the task with 0.15.0, before you go back.** Every other task and every new run work in 0.14.0.
2. **A daemon running.** 0.14.0 and a 0.15.0 daemon do not talk to each other: `status` still reads the store and says "this mimlys is 0.14.0 and the daemon runs 0.15.0; they do not talk to each other: run `mimlys daemon restart` to restart it under this version", and `run`, `task pause`, `daemon status` and `daemon start` fail with that sentence. **Stop the daemon with 0.15.0's `mimlys daemon stop` first:** it names a task whose step failed, which 0.14.0's does not (such a task stays `running` and is recovered by the next command that writes). (0.14.0's own `daemon stop` and `daemon restart` do work on a 0.15.0 daemon, in 0.14.0's words: `the daemon (pid N) stopped` and `paused task ... at its boundary`; `daemon restart` then starts a 0.14.0 daemon, which 0.15.0 in turn asks you to restart.)
3. **`recovery.auto_resume = true` and no daemon.** Set it to `false` before you go back. Otherwise 0.14.0 resumes a task it recovers and nothing drives it: the task sits `running`, and every later `run` or `task resume` fails with a conflict (`1 task(s) already running; LIM-X1 allows 1`).

Also: **a configuration that `mimlys init` wrote loads in 0.14.0**, as it is. **A `demo/` folder in your data directory** (a demo you kept, or one that was stopped) is ignored by 0.14.0, which does not list it, count it or refuse because of it; remove `demo/` by hand when you want the space.

### 0.14.0, in short

Release 0.14.0 (milestones M1 to M9: 0.13.0, which is 0.12.0 plus adaptive effort, part one, plus the local daemon, RFC 014: a task followed, approved, answered or cancelled from any terminal, `--detach`, and one queue for your tasks, opt-in; upgrade from 0.13.0) is the deterministic core, the sandbox, the transactional workspace, a local model behind any
OpenAI-compatible server (llama-server, Ollama), external tools over the
Model Context Protocol with [rypsok](https://github.com/nabbisen/rypsok) as
the first server, and declared host tools under the platform's confinement:
on Linux Landlock, seccomp and tree termination, with `cargo test` as the
demonstration; on Windows an AppContainer and a Job Object, verified by the
clause suite, where `cargo` itself cannot run yet (current Windows refuses
an AppContainer the `NUL` device cargo's child processes open); on macOS a Seatbelt profile the worker applies to itself, with every mandatory clause enforced and no clause to accept, and `cargo test` as the demonstration.


### Upgrading from 0.13.0

0.14.0 adds the local daemon, **opt-in: nothing changes until you start one** (`mimlys daemon start`, or `[runtime] serve = "on_demand"`). Without one every command runs embedded as before. With one running, it holds the store and runs every client's tasks, so that a task can be followed, approved, answered or cancelled from any terminal, `--detach` returns once the task runs, and a second task waits in a line that says what it waits behind; the same on Linux, macOS and Windows (a Unix socket, a named pipe); see "Running mimlys as a daemon" in the book. **Read first:** closing the terminal of an embedded command now pauses its task, as Ctrl-C does (it ended the process before, and the next command recovered the task `halted`); on Windows the console's close is the same signal, but Windows ends the process a few seconds after it, and a step that has not ended by then leaves the task `running` to be recovered as before. A wait in a daemon's line is recorded (`task.line_changed`) and counted (`line_wait_ms`, `line_waits` in `metrics`). Events carry `request_id`, `workspace.promotion_failed` carries `error_kind` and `error_detail`, and `status` lists the tasks that have not started and says the mode in force; a script that reads them sees the new fields. The daemon is a new local surface (THR-39): only your account reaches it, both ends check each other, the daemon refuses its own tree, and a changed configuration or secret is refused; the residual is in the Security section of the [CHANGELOG](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md), which also says that no vulnerability of 0.13.0 is fixed in 0.14.0. The store's schema is unchanged (version 4), `config_version` stays 2 with two new keys (`daemon_idle`, `serve`), and **0.13.0 can open a store 0.14.0 has written**: it shows `task.line_changed` and `daemon.refused` by name and does not show the new fields. **Going back:** stop the daemon first (with 0.14.0, `mimlys daemon stop`: 0.13.0 has no such command, and while a daemon holds the store a 0.13.0 command that writes is refused), and remove `daemon_idle` and `serve` from your configuration, which 0.13.0 refuses as unknown.

### Upgrading from 0.12.0

0.13.0 adds adaptive effort, part one. **Read first:** the configuration is `config_version = 2`, with `[backends.<name>]` for `[backend]`; a version-1 file still loaded and ran as before through 0.15 (from 0.16 it is refused, naming the two edits: `config_version = 2`, and `[backend]` renamed `[backends.default]`). A backend whose URL is not on this machine must now be declared `locality = "remote"` (with `policy.remote_backend_allowed` and a profile with `external = true` for a task to use it): a 0.12.0 file that declared a LAN address `local` stops loading, and says which backend and which host. A backend's redirect is no longer followed, and a task's backend is checked against its profile at every start, not only at its creation. `run` and `task new` no longer create a task whose backend does not answer (0.12.0 created it and halted it). New: `--effort quick|standard|deep` (a budget and a backend per level; `deep` is the larger model you name, refused until `[effort.deep]` is configured), several backends, `mimlys model probe` (whether a model acts on this machine, never whether it finishes), `--plan-first` (a plan you approve before anything acts) with `approve --note`, and what a task cost in `task show`. Commands of 0.13 show a word that a later release wrote by its name and go on, instead of failing. No vulnerability of 0.12.0 is fixed in 0.13.0; the checks that REQ-SEC-010 asks for are hardening (see the Security section of the [CHANGELOG](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md)). The store's schema is unchanged (version 4), and 0.12.0 can open a store 0.13.0 has written as long as no task waits for its plan: a task that waits for its plan (`wait_kind: plan`) makes 0.12.0's `status`, `task show`, `events` and every writer fail, and `events` of a task that went through a plan wait fails in 0.12.0 (decide or cancel plan waits with 0.13 before you go back); 0.12.0 also refuses a version-2 configuration.

### Upgrading from 0.11.1

0.12.0 keeps the whole of what a tool returned or printed, and `mimlys task output` shows it; it also bounds several runtimes of yours on one machine: all of them together run at most two executions at once (`admission_slots`) and send one request at a time to a model engine (`max_in_flight`), a task that waits says `waiting` and why, `mimlys status` lists who runs and who waits, and a host tool's tree is held to half the cores where the system allows (`cpu_share`; on Linux in practice it is not, and the book shows how to bound the runtime with `systemd-run`). It fixes a defect of 0.11.1 and earlier: a tool that printed more than about 600 KB ended the worker and its execution. No vulnerability of 0.11.1 is fixed in 0.12.0 (see the Security section of the [CHANGELOG](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md)). The store's schema is unchanged (version 4), and 0.11.1 can open a store 0.12.0 has written, except that its `events` command cannot read a task that waited for a slot; 0.11.1 refuses a configuration that sets the new keys. A configuration with `[sandbox] output_bytes` above 16 MiB no longer loads.

### Upgrading from 0.10.0

0.11.0 closes the two residuals 0.10.0 stated (on Windows a host tool of one task could read and change another task's tree, and on macOS a host tool could outlive its worker) and the audit's smaller findings; see the Security section of the [CHANGELOG](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md). Until you upgrade, do not grant host tools to tasks running code you do not trust (on Windows, not beside tasks you do). **On Windows the first start of 0.11.0 moves the installation's permissions once and can take a while on a large data directory**; `status` says so meanwhile. The store's schema is unchanged (version 4). A configuration whose host tool reads the data directory, or a path that covers it, no longer loads, and `read_file`'s `max_chars` is at most 8 000.

### Upgrading from 0.9.0

0.10.0 changed the store's schema to 4, so 0.9.0 refuses a store that 0.10.0 or later has opened, and `mimlys rollback <task> --promotion` asks (a script passes `--yes`).

