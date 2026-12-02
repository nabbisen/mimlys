# Getting started

mimlys 0.14.0 (milestones M1 to M9, with decisions as native tool calls, the read-only open and the storage view, the user's copies of what a tool printed, operation on one machine, effort levels with several backends and a fitness probe, plan first, the local daemon (opt-in), and the fixes of an independent audit) is the deterministic core with the sandbox,
the transactional workspace, a local model, external tools and confined host
tools (on Linux with `cargo test` as the demonstration; on macOS a Seatbelt
profile with every mandatory clause enforced and no clause to accept, and
`cargo test` as the demonstration; on Windows the
confinement is verified, but `cargo` itself cannot run yet): a task runs one validated step at a time
against a private copy of your project, with the built-in file tools,
`run_script` (JavaScript) and `run_wasm` in a Wasmtime sandbox inside a
separate worker process, approvals, questions, budgets and durable records.
Every write action is a transaction over the workspace: a snapshot before, a
snapshot after, and a rollback when it fails. Nothing reaches your project
until you promote it. The decisions come from a local model through any
OpenAI-compatible server (llama-server, Ollama), or from the scripted fake
backend that the examples below use. **The model, plainly:** 0.9 asks the
model for its decision through the engine's native function calling. With it,
one model on one task was measured to work: Qwen2.5-7B-Instruct (Q4_K_M)
repaired the M4 task (a failing test in a small JavaScript project) in 9 of
10 runs, 4 of 5 on llama.cpp and 5 of 5 on Ollama; the run that did not finish
ended by asking the user a question. A model that does not return structured
calls does not act, and under 0.8's decision format (still available as
`decision_transport = "envelope"`) no measured model acted (the
[M4 report](./maintainers/m4-report.md), §6). That is one model, one task and
ten runs on one machine, a result to repeat on your own model rather than a
promise; the fake backend below needs no model at all. On Linux a declared toolchain command
such as `cargo test` runs under kernel confinement (see
[Host tools](./reference/host-tools.md)).

## Install

```sh,untested=install
cargo install mimlys --locked
mimlys interpreters install javascript
```

```powershell,untested=install
cargo install mimlys --locked
mimlys interpreters install javascript
```

`--locked` builds with the dependency versions this release was tested with: the
exact pins of Wasmtime and the MCP SDK are in the lock file, and without it every
other dependency is resolved to whatever is newest on the day you install.

The second command downloads the pinned QuickJS-NG build, verifies its
SHA-256 and stores it under the data directory; `mimlys interpreters list`
shows what is installed. Offline, give the file with `--from FILE`.

The `mimlys` binary embeds the runtime and starts `mimlys-worker` (installed
beside it) for sandbox executions. Data lives in the platform's user data
directory (`~/.local/share/mimlys`, `%LOCALAPPDATA%\mimlys`,
`~/Library/Application Support/mimlys`), or where `runtime.data_dir` points.

## First run

With a local model, point the configuration at it (see
[Configuration](./reference/configuration.md#a-local-model); what was measured
to work is above) and run:

```sh,untested=model
mimlys run "fix the failing test in this project" --scope .
```

```powershell,untested=model
mimlys run "fix the failing test in this project" --scope .
```

Without one, write a decision script for the fake backend, one decision per
step; everything below works the same way with a model:

```json
[
  {"decision": "plan", "steps": ["read the file", "fix it"]},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "src/lib.rs"}},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "src/lib.rs", "content": "fn a() -> i32 { 1 }\n"}, "reason": "apply the fix"},
  {"decision": "complete", "summary": "done"}
]
```

Point the configuration at it and ask for approval before every write:

```toml
config_version = 2

[backends.default]
kind = "fake"
script = "/path/to/script.json"

[policy.profiles.workspace]
approval_tools = ["write_file"]
```

Run a task on your project:

```sh,untested=illustration
mimlys --config mimlys.toml run "fix the failing test" --scope .
```

```powershell,untested=illustration
mimlys --config mimlys.toml run "fix the failing test" --scope .
```

mimlys copies the project (without `.git/`, `target/`, `node_modules/`,
secrets and the like) into a private workspace, prints each event as it
happens, and stops at the write with the approval prompt:

```text
Approval required · task 01a1… · step 2
Tool         write_file
Effect       workspace_write · reversible: yes · idempotent: yes
Will         create or overwrite the file "src/lib.rs" in the workspace
Arguments    path = "src/lib.rs" (resolved: "…/workspaces/01a1…/tree/src/lib.rs") · content = "fn a() -> i32 { 1 }\n"
Grants used  tool:write_file
Expires      never
Model's stated reason (untrusted): "apply the fix"
[a]pprove   [r]eject (the model proposes again)   [h]alt (reject and halt)   [g]rant …   [v]iew (every argument in full)
```

The card names every argument, the paths first, and gives each value its own
share of the card, so that a long value cannot push another one out of sight; a
value that is cut says how many characters are missing (`… (120 more
characters)`). Press `v` (or run `mimlys task show <task> --arguments`) to see
every argument in full before you decide.

Press `a`. The action runs, the task completes, and your project is
untouched: the change is in the workspace under the data directory.

## Bringing the result into your project

```sh,untested=illustration
mimlys promote <task>
```

```powershell,untested=illustration
mimlys promote <task>
```

The command shows the diff between what the task started from and what it left (a
unified diff per text file), refuses when you changed one of the target
files in the meantime (it lists them), and otherwise asks before writing.
The targets are backed up first, and the backup is stored before the first
file of your project is written, so `mimlys rollback <task> --promotion <id>`
puts them back. It lists the paths it will restore and asks; without a
terminal it needs `--yes`. `mimlys promote <task> --patch` prints a patch and
writes nothing. Nothing but `promote` ever writes to your project.

A promotion removes only the paths its diff lists. A directory the task
deleted is removed only when it is empty, after the entries the diff lists in
it; if your project holds other files there (a `.env`, keys, a nested `.git/`, files you added
since), `promote` refuses and names them. If a promotion fails part-way, or
the process stops while it writes, mimlys restores what it had written from the
backup and records the promotion `failed`, saying so. If even that restore
fails, the backup is kept, and the message names the command that restores the
project from it: `mimlys rollback <task> --promotion <id>`.

`mimlys rollback <task>` restores the workspace to its latest snapshot, or
to any snapshot `task show` lists. `mimlys task new "goal" --from-task <id>`
starts a new task from a finished one's latest snapshot, with its grants and
a short history.

## What stays on disk, and how it leaves

Nothing expires. A task owns its workspace, its snapshots and its captured
outputs; `mimlys task list` and `mimlys task show` show each task's
footprint. When you are done:

```sh,untested=illustration
mimlys task delete <task>
```

```powershell,untested=illustration
mimlys task delete <task>
```

The command shows what will go (and that any promotion of that task can no longer be
reversed), asks, and removes it. If a file cannot be removed it says so, with
its path, and that the task is deleted anyway: `task <id> is deleted; N
path(s) could not be removed and are left to the next start: …` (the exit code
is 1, so that a script does not read it as a clean removal). The task's events stay as audit unless you
add `--audit`. Copying the data directory while mimlys is not running is a
complete backup. To see what is stored and to remove finished tasks in bulk,
see [Storage](./reference/storage.md): `mimlys status --storage` and
`mimlys task prune`.

## Several projects, several jobs

- **One store per user.** By default every project you work on shares one data
  directory, so `mimlys task list` shows every task, whichever project it
  works on; each task has a private copy of its own project (`--scope`). What
  the store holds, and how to tidy it, is in [Storage](./reference/storage.md).
- **One job runs at a time, and a second terminal can watch.** A task runs
  inside the `mimlys` process that drives it, and that process holds the store
  for writing while it runs. From another terminal you can read, and reading
  never says "locked": `mimlys status` tells you `store: in use by runtime
  <pid> since <time>`, and `task list`, `task show`, `events --follow` and
  `metrics` answer from what the running process has committed.
  Acting is another matter: a command that writes (`run`, `approve`, `task
  cancel` …) from a second terminal waits one second and then says `the store
  is in use by runtime <pid> since <time>`, naming the process that holds it.
  Finish or stop the first job, or approve from the terminal that runs it.
- **Two runtimes, on one data directory or on two, share the machine fairly.**
  Each runtime keeps its own bounds on memory, processes and time, and all of
  your runtimes together run at most `admission_slots` executions at once (two
  by default; `[runtime]` in the [configuration](./reference/configuration.md)).
  An execution is the stretch in which a tool runs: an idle runtime, a
  `follow`, and a task that waits for your approval cost nothing and take no
  slot. The runtimes find each other through a small registry that mimlys keeps
  under your own runtime directory (`$XDG_RUNTIME_DIR/mimlys` on Linux,
  `~/Library/Application Support/mimlys/run` on macOS,
  `%LOCALAPPDATA%\mimlys\run` on Windows); it holds one tiny file for each slot
  taken, no task content, and nothing else on your machine, a tool a task runs
  included, can write to it.
- **What `waiting` means.** When every slot is taken, the next execution
  waits for one. The task stays `running`, and `mimlys task show <id>` says why,
  for example `waiting for a free slot: 2 of 2 (admission_slots) taken by
  runtimes 4242, 4343`; `mimlys status` lists every runtime that is running or waiting, with
  its process, data directory and task, the slots taken against the limit and
  the engine gates held. Ctrl-C once ends the wait: the action never starts and the
  task pauses, as for any action that has not begun. The wait is bounded by
  nothing but the task's own deadline, which keeps counting while it waits.
  The words never mean anything else: `running` is a runtime that holds a slot
  or a gate, `waiting` one that waits for it, and a `slot` is one of the
  `admission_slots` executions.
- **One request at a time to your model engine.** The same registry holds a
  gate for each model endpoint: `max_in_flight` model requests of yours (one by
  default; `[backends.<name>]` in the [configuration](./reference/configuration.md)) may
  be in flight to one URL across all your runtimes. A llama-server started with
  several slots serves several requests in parallel by design, and `max_in_flight`
  is how you tell mimlys so; an engine that swaps models, or queues, by its own
  rules gets one request at a time. A second runtime's request waits for the
  gate (the task stays `running`; `task show` says `waiting for the engine
  at <url>: 1 of 1 (max_in_flight) in flight, held by runtime <pid>`,
  and `mimlys metrics` counts the wait as `engine_wait_ms`), and Ctrl-C once
  ends the wait with nothing sent. `mimlys status` asks the engine without
  taking the gate, so it answers whatever is in flight. The request's own
  deadline starts when it is sent, not when it starts waiting.
- **If the registry cannot be used,** your work goes on. A runtime that cannot
  read or write the registry within two seconds runs as if it were alone, says
  so with a warning, records `task.admission_changed` with the state
  `unadmitted` and the reason in the task's events (for a lock that stays
  held: `the registry's lock is held by another operation (of this runtime or
  another)`), and `mimlys status` shows
  `admission: unavailable (<reason>)` until the registry works again. A
  runtime that ended without returning its slot (killed, or the machine lost
  power) leaves a stale entry; the next runtime that takes a slot removes it,
  and `mimlys runtime reap` shows and removes what a crash left.
- **Why a task waits.** A task whose execution cannot start waits for
  admission, as above. A runtime also runs at most one task at a time
  (`LIM-X1`), so resuming a second is refused with `conflict: 1 task(s)
  already running; LIM-X1 allows 1` and the task stays as it was (a command
  drives one task, so you rarely meet this); that is a refusal, not a wait.

<!-- tested -->
```sh,untested=illustration
mimlys task list
mimlys status
mimlys events <task> --follow
```

```powershell,untested=illustration
mimlys task list
mimlys status
mimlys events <task> --follow
```

## What to look at next

- `mimlys task show <id>` shows the task, its plan, its grants and any pending item.
- `mimlys events <id>` lists every recorded event; `mimlys metrics` counts them and reports the context size, the prefix reuse and the tokens per task.
- `mimlys status` shows the data directory, the backend with what the probe found, the engine, the tier
  and, clause by clause, what this machine's confinement enforces.
- `mimlys check` validates the configuration and prints it resolved.

Without a terminal (a pipe, `--json`), a task that needs you stops with a
message naming the command to run: `mimlys approve <id>`, `mimlys reject
<id>`, `mimlys answer <id> <text>`. The command continues the task in its
own process.

Press Ctrl-C once to pause: the step in flight starts no new action, and the task
pauses when what is in flight has finished; twice to cancel. An action that
cannot be undone (an external write, a host write, an external read that is not
repeatable) is never interrupted by the first press: the process says which one
it waits for and why, and a second press interrupts it anyway. What such an
action did is then unknown, as it is when it reaches its deadline or a limit, or
its connection is lost: the task halts with `unknown_outcome` and names the
action, so that you can check what it did before you resume (see
[Signals](./reference/cli.md#signals)).
`mimlys task resume <id>` continues a paused or halted task; a budget halt
takes `--extend-steps` or `--extend-deadline`.
