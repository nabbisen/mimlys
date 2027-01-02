# Command line

`mimlys` is one program with a command for each thing you do: one process per
command, with your operating-system user as the identity recorded on every
decision. This page says what each command does, what it prints and what it
refuses. The table under "The commands" lists them all, each with a link to an
example that runs; the sections after it say the rest.

A limit is given as its value. The id after it (`LIM-O3`) names its row in
[Limits and defaults](../maintainers/limits-and-defaults.md).

## What a command does with the store

The store is the data directory's database and files. A command meets it in
one of three ways.

- **It writes: it takes the lock.** A second command that writes waits one
  second (LIM-O3) and then fails with `the store is in use by runtime <pid>
  since <time>`, naming the process that holds the lock: exit code 1, error
  kind `conflict`, and `detail.holder_pid` in `--json`. When a daemon holds the
  store the message says so and ends with what to do:
  `the store is in use by the daemon (pid <pid>) since <time>: this command does
  not run beside it; the commands that run tasks go through it, and for this
  one run `mimlys daemon stop` first`. Every command not named in the next two
  items takes the lock, `interpreters list` and `interpreters install`
  included, when no daemon serves the data directory. With a daemon, the
  commands that change tasks go through it, and `interpreters list` and
  `interpreters install` run beside it without the lock (`install` writes the
  module whole).
- **It only reads: it opens the store as a reader.** `status`, `events`,
  `metrics`, `task list`, `task show`, `task output`, `toolchain list` and
  `promote --patch` take no lock. They answer while another process runs a
  task, say so and never say "locked". They change nothing in the store:
  no recovery, no reaping of a leftover worker, no migration, no
  `runtime.started` event. They show what is committed. `status` does start
  each configured tool server to list its tools, and stops it again, so a
  server with effects of its own (a lock, a write) sees one more start; on macOS
  it may also fill the `xcrun` cache, which lies outside the store.
- **It opens no store of yours.** `check` and `runtime reap` open none, `demo`
  opens a store of its own, and `init` opens the store of the file it has just
  written only to install the interpreter or run the probe. The `daemon`
  commands talk to the daemon, and `daemon start` starts the process that holds
  the lock.

What a reader says of the store:

- If the last runtime ended in the middle of a task, `status` says `recovery
  pending: the next command that writes recovers it`.
- If another process holds the store, `status` says `store: in use by runtime
  <pid> since <time>`.
- A store written by a newer mimlys is refused, with the reason. A store
  written by an older mimlys says `migration pending`, and the next command
  that writes migrates it.

Steps run only in the process that drives the task: the command, or the
daemon. A command that leaves a task `running` follows it until the task waits,
pauses, halts or ends. `--detach` (on `run`, `task new`, `task resume`,
`approve`, `reject` and `answer`) returns when the task is running and leaves
it to the daemon.

A command that the task's state does not allow (resuming a finished task,
deciding when nothing is pending) is refused with error kind `state`.

## Global options

- `--config FILE`: the configuration file. Without it, `MIMLYS_CONFIG`, else
  `mimlys/config.toml` in your configuration directory when it exists (`~/.config`
  on Linux, `~/Library/Application Support` on macOS, `%APPDATA%` on Windows).
- `--json`: print one JSON value on standard output instead of text. Each
  command's value is a row of [JSON output](#json-output). A command that
  would ask you a question asks nothing under `--json`. A usage error (exit
  code 2) prints its text on standard error and no JSON, even under `--json`.

Both are accepted before or after the command. `--help` and `--version` print
and exit with code 0.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success. |
| 1 | A runtime or configuration error: the command failed. Its error kind is on the line `error (<kind>): …`, or in `--json`. |
| 2 | A usage error: the command line does not parse (an unknown flag, a missing argument, two flags that exclude each other such as `--approval` and `--plan`, a value outside its list such as `--effort fast`). |
| 101 | **Not covered.** mimlys ended after a defect of its own. |

0, 1 and 2 are covered by [the contract](../maintainers/contract.md); 101 is
not.

On a defect of its own mimlys writes two JSON lines on standard error and
ends with 101: the first says what panicked and where
(`a panic of mimlys was not contained`), the second says that mimlys ended
after a defect of its own and what to do (`mimlys ended after a defect of its
own`). A daemon also writes both lines into its log. There is one exception: if
the ending itself is held up for more than five seconds, the process is
aborted instead, and on Linux and macOS it ends by `SIGABRT`.
[When something goes wrong](../when-something-goes-wrong.md) shows the two
lines.

## A task and a duration

- A `<task>` is an id or a unique prefix of at least four characters. Fewer is
  refused (`invalid_request`), a prefix that several tasks share is refused
  (`invalid_request`, asking for more characters), and one that matches none
  is `not_found`. An action, a grant, an approval request, a snapshot and a
  promotion are named the same way, by an id or four characters or more of it.
  For a snapshot or a promotion a text of fewer than four characters is
  `not_found` unless it is a whole id, and several matches are `invalid_request`.
- A duration is `30s`, `15m`, `2h` or `1d`; a bare number is minutes. Anything
  else is refused (`invalid_request`: ``not a duration; use a number with s, m,
  h or d``). Durations are written for `--deadline`, `--extend-deadline`,
  `--older-than` and `[effort.<level>] deadline`.

## The commands

Each row gives the command with its main arguments, one line of what it does,
a link to its section, and a link to a page that runs it.

| Command | What it does | Section | Example |
|---|---|---|---|
| `demo [--yes] [--keep]` | See mimlys work with no model, in a store and a project of its own | [demo](#demo) | [here](../getting-started.md#4-the-demo) |
| `init [--engine ENGINE] [--url URL] [--model NAME] [--yes]` | Write a first configuration for a model on this machine | [init](#init) | [here](../getting-started.md#5-your-model) |
| `check` | Validate the configuration and print it | [check](#check) | [here](../when-something-goes-wrong.md#when-something-goes-wrong) |
| `status` | Say whether a task can run now, then show the runtime | [status](#status) | [here](../several-tasks.md#the-short-version) |
| `status --storage` | Show what the data directory holds | [status --storage](#status---storage) | [here](./storage.md#seeing-what-is-stored) |
| `model probe [<backend>]` | Measure whether a model acts on this machine | [model probe](#model-probe) | [here](../model.md#is-this-model-appropriate-mimlys-model-probe) |
| `run <goal> [options]` | Create and start a task, follow it | [run and task new](#run-and-task-new) | [here](../getting-started.md#6-a-first-task) |
| `task new <goal> [options]` | Create a task, or fork one; start it unless `--hold` | [run and task new](#run-and-task-new) | [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `task show <task> [--arguments]` | Show a task: its cost, plan, grants and what it waits for | [task show](#task-show) | [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `task list` | List every task | [task list](#task-list) | [here](../several-tasks.md#the-short-version) |
| `task output <task> [<action>] [options]` | Show what an action produced, whole | [task output](#task-output) | [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `task resume <task> [options]` | Continue a created, paused or halted task | [task resume](#task-resume) | [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `task pause <task>` | Pause a task | [task pause](#task-pause) | [here](../running-as-a-daemon.md#--detach) |
| `task cancel <task>` | Cancel a task | [task cancel](#task-cancel) | [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `task prune [options]` | Delete finished tasks in bulk | [task prune](#task-prune) | [here](./storage.md#reclaiming-space) |
| `task delete <task> [--audit] [--yes]` | Delete one finished task | [task delete](#task-delete) | [here](./storage.md#reclaiming-space) |
| `approve <task> [options]` | Approve the pending action or plan | [The decisions](#the-decisions-approve-reject-and-answer) | [here](../how-a-task-runs.md#how-an-action-is-checked) |
| `reject <task> [options]` | Reject the pending action or plan | [The decisions](#the-decisions-approve-reject-and-answer) | [here](../how-a-task-runs.md#how-an-action-is-checked) |
| `answer <task> <text>` | Answer the pending question | [The decisions](#the-decisions-approve-reject-and-answer) | [here](../how-a-task-runs.md#what-your-goal-becomes) |
| `grant <task> KIND SCOPE` | Issue a grant to a task | [grant and revoke](#grant-and-revoke) | [here](../how-a-task-runs.md#how-an-action-is-checked) |
| `revoke <task> <grant>` | Revoke a grant | [grant and revoke](#grant-and-revoke) | [here](../how-a-task-runs.md#how-an-action-is-checked) |
| `events [<task>] [--since N] [--follow]` | Show events in order | [events](#events) | [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `metrics [--task T]` | Show counts derived from the events and records | [metrics](#metrics) | [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `rollback <task> [--snapshot S]` | Restore the workspace to a snapshot | [rollback](#rollback) | [here](../getting-started.md#7-bringing-it-in) |
| `rollback <task> --promotion P [options]` | Reverse a promotion from its backup | [rollback](#rollback) | [here](../getting-started.md#7-bringing-it-in) |
| `promote <task> [options]` | Write the workspace's changes to the project | [promote](#promote) | [here](../getting-started.md#7-bringing-it-in) |
| `runtime reap` | Remove the registry's stale entries | [runtime reap](#runtime-reap) | [here](../several-tasks.md#the-details) |
| `daemon start [--foreground]` | Start the daemon of this data directory | [The daemon commands](#the-daemon-commands) | [here](../running-as-a-daemon.md#starting-stopping-restarting) |
| `daemon stop` | Pause the running tasks and end the daemon | [The daemon commands](#the-daemon-commands) | [here](../running-as-a-daemon.md#starting-stopping-restarting) |
| `daemon restart` | Stop it, start it, resume what the stop paused | [The daemon commands](#the-daemon-commands) | [here](../running-as-a-daemon.md#starting-stopping-restarting) |
| `daemon status [--log [LINES]]` | Show the daemon, its clients and tasks | [The daemon commands](#the-daemon-commands) | [here](../running-as-a-daemon.md#starting-stopping-restarting) |
| `toolchain list` | Show the paths host tools read | [The toolchain commands](#the-toolchain-commands) | [here](./host-tools.md#what-toolchain-list-shows) |
| `toolchain grant <path> [--yes]` | Windows: let the worker read a toolchain directory | [The toolchain commands](#the-toolchain-commands) | [here](./host-tools.md#windows) |
| `toolchain revoke <path> [--yes]` | Windows: take that permission away | [The toolchain commands](#the-toolchain-commands) | [here](./host-tools.md#windows) |
| `toolchain revoke --all [--yes]` | Windows: remove every permission before an uninstall | [The toolchain commands](#the-toolchain-commands) | [here](./host-tools.md#windows) |
| `interpreters list` | Show the configured interpreters | [The interpreters commands](#the-interpreters-commands) | [here](../install.md#the-javascript-interpreter) |
| `interpreters install <language> [--from FILE]` | Verify and install an interpreter build | [The interpreters commands](#the-interpreters-commands) | [here](../install.md#the-javascript-interpreter) |

Every command below has the same parts, in this order: its synopsis; what it
does; its options; what it prints, in text and with `--json` (the command's
row of [JSON output](#json-output)); and what it refuses, with the error
kind. A part that a command does not have is left out.

## `demo`

`mimlys demo [--yes] [--keep]`

See mimlys work in a minute, with no model: one task from start to finish, in
a store and a sample project of its own, made under `demo/` in your data
directory and removed at the end. A script of decisions stands in for the model.
It makes a plan, reads the one file of the sample (`greeting.txt`, with a
spelling mistake) and proposes to write it fixed, which stops at the real
approval card. Then the task completes, `promote --patch` shows the change,
`promote` asks and writes it into the demo's own `project/`, and the file is
read back.

It reads nothing of your configuration but the data directory it names, never
your own tasks, files or engine, and a daemon beside it neither serves nor sees
it. The demo's profile asks before a write and says `on_reject = "halt"`.

**Options**

- `--yes`: it asks twice (the write and the promotion). With no terminal, or
  with `--json`, it needs `--yes`, which approves both and says `(approved by
  --yes)` each time.
- `--keep`: leave the directory and print the commands that look at it
  (`mimlys --config <dir>/config.toml task show <task>`). Without it the
  directory is removed, and the demo says so.

**Prints**

- The lines that begin with a time are mimlys's own record of the task, as
  `mimlys run` prints them; one sentence before the first says so.
- At the card, `[r]eject` halts the task (the card says so), and so does
  `[h]alt`; nothing is written and the demo ends there. A stop signal
  (Ctrl-C) at the card ends the demo as well: it says that the task was
  stopped, removes its directory and leaves your store as it was.
- The exit code is 0 when the demo ran to its end, whatever you chose, and
  when it was stopped at the card, as `mimlys run` ends when stopped there.
- A demo that was killed leaves its directory; the next demo removes it and
  says so, and [`status --storage`](#status---storage) lists it while it is
  there. A kept one is listed too, and only you remove it.
- With `--json`: one document and nothing else on standard output (row `demo`).

**Refused**

- No terminal and no `--yes`, or `--json` without `--yes`: refused before
  anything is made (`invalid_request`).

## `init`

`mimlys init [--engine llama-server|ollama|other] [--url URL] [--model NAME] [--yes]`

Write a first configuration for a model on this machine, at the path `check`
reads (`--config FILE`, else `MIMLYS_CONFIG`, else the platform's). **A file
that is there is never changed**: init names it and stops. The file is written
whole (beside it, then moved into place; mode 0600 on Unix) and is commented
for a person.

With a terminal and no flags it asks which engine you run (llama-server,
Ollama, another OpenAI-compatible server on this machine, or none yet),
whether to look for it, which model, whether to install the JavaScript
interpreter (the question names the address and the hash the download is
checked against) and whether to run the fitness probe of `model probe`.

- **A look** is one listing of models at the engine's address and the engine's
  own read-only reports of its context, within five seconds (LIM-M4). **A look
  sends no completion request**, which would load the model in Ollama: only
  the probe, after you agree to it, does.
- The address must be on this machine (`localhost`, `127.0.0.0/8` or `::1`):
  any other is refused with nothing written. Init never writes
  `locality = "remote"`, never downloads a model and never edits a file.
- "None yet" writes the file with `[backends.default]` commented out, which
  `check` accepts.
- The interpreter and the probe are `interpreters install` and `model probe`,
  run on the file just written. If another process holds that store they are
  skipped and init says so; the file is written all the same.

**Options**

- `--engine llama-server|ollama|other`: which engine. `--url` alone means
  `other`.
- `--url URL`: where it listens; the usual address of `llama-server` (port 8080)
  or `ollama` (port 11434) by default. `other` needs it.
- `--model NAME`: the model, as the engine names it. Without it init uses the
  one the engine lists.
- `--yes`: without a terminal the flags answer, and `--yes` agrees to look, to
  install the interpreter and to probe.

Without a terminal and with no flag, it writes the commented template, with no
model yet (exit code 0).

**Prints**

It says the engine's context when that is below what a task needs, how the
probe came out (as `model probe` says it), and ends with the next step. With
`--json`: row `init`.

**Refused** (`invalid_request`, nothing written)

- A file at the path, of any kind.
- With `--engine` or `--url`, no terminal and no `--model`: no `--yes` either
  (init cannot choose the model, and says to name it or add `--yes`), an engine
  that lists several models (it names them), one that lists none, or one that
  does not answer.
- `--model` with no engine, `--engine other` with no `--url`, an address that is
  not on this machine, or a URL that does not parse.

## `check`

`mimlys check`

Validate the configuration and print it, in the form of `config_version = 2`,
with the secrets as references. A reader's view of the file: it opens no store.

**Prints**

- The source of the configuration, the data directory and `configuration ok`.
- One line for a file with no backend named `default` (the commands that run
  steps refuse), a warning for a data directory inside the temporary
  directory, and a line for each external tool, host tool and server whose
  declaration needs a word (`undeclared`, a short shutdown wait,
  `allow_paths`).
- With `--json`: row `check`.

**Refused**

- A file that does not load, with the key and the reason (`invalid_request`).
- A version-1 file: `config_version = 1 is no longer read: set config_version
  = 2 and rename [backend] to [backends.default]` (`invalid_request`).

## `status`

`mimlys status`

Say whether a task can run now, then show the runtime. It is a reader: it
answers while another process runs a task, and it recovers nothing.

**Prints**, in this order (the order the program prints them in):

1. **The headline:** `ready: yes`, or `ready: no (<why>)`, then `next: <one
   step>`. The reason is the first of six that holds:
   - `configuration_invalid`: the configuration does not load; the error
     follows and the exit code is 1.
   - `no_backend`: the default backend cannot decide (no model is configured,
     or a fake backend has no script). `next` says to run `mimlys init` when
     there is no configuration file, and the file's path and the book's page
     when there is one, since init never edits a file.
   - `backend_unavailable`: it does not answer within five seconds (LIM-M4),
     naming its URL.
   - `model_not_listed`: it answers and does not list the configured model,
     naming those it lists.
   - `daemon_differs`: a daemon serves this data directory and would refuse
     what this command changes, because it runs another version, another
     configuration file or another value of a secret; the step is `mimlys
     daemon restart`. What only reads is served all the same.
   - `store_in_use`: another runtime of yours holds the store, and `status`
     names it. The daemon that serves you holds it by design and is no reason;
     one that does not answer yet or any more is `store_in_use` too, with its
     mode line naming it as starting or ending.
2. The version, the data directory and the mode: `mode: embedded`, or served
   by the daemon, with its process and socket.
3. **Every configured backend**, probed at once within one limit (five seconds,
   however many there are), one line each, the one named `default` first:

   ```text
   backend         <name>: <kind> <model> (<locality>); reachable, model listed; resident yes|no|unknown; decision transport …; context …; last probe: <class>, measured on this machine on <date>
   ```

   - `reachable` is `unreachable` for a backend that does not answer, `no
     script` for a fake backend without one, and `reachable, model not listed`
     when the model is not among those listed.
   - `resident` is whether the engine holds the model in memory. It is
     Ollama's word, from `/api/ps`; `yes` for a llama-server, which holds the
     one model it was started with (it says the process holds the model, not
     that its pages are still in memory: after other programs' use of memory
     the first request may wait for the disk); `unknown` for another engine.
     The clause is written for a backend that answers only.
   - The decision transport, with the engine's reason when `auto` chose the
     envelope, and the structured-output mode of the envelope transport.
   - The engine's context: `context: <n> tokens per request (needs about
     <m>)`, or `context: unknown (needs about <m>)` where the engine reports
     none, worded `context: unknown (Ollama sets it when it loads the model;
     needs about <m>)` for an Ollama that has not loaded the model.
   - `last probe` is read from `probe-results.json` in the data directory,
     which `model probe` writes: the class and its date, `not probed`, or
     `unreadable (…)` when the record cannot be read. A result measured with
     another model than the backend names now says so.
   - A backend that cannot be used as configured (a `schema` mode its server
     refuses, a `fake` script that cannot be read) has one line that says
     `cannot be used: <reason>` where the findings would be. The others are
     shown as ever, and the exit code stays 0.
4. **The three effort levels**, one line each, with the backend and the keys the
   level sets:

   ```text
   effort    quick     backend default (qwen2.5-7b-instruct); steps 22, deadline 10m
   ```

   `not configured: …` says that a level would be refused for want of a key
   (`deep`, until `[effort.deep]` is configured); `refused for the default
   profile` that `effort_max` forbids it. [Effort levels](./configuration.md#effort-levels)
   explains the levels.
5. **The tier line,** and then the context warnings of the backends above:
   Below the need, one `warning:` line says what to set: `num_ctx` in an
   Ollama Modelfile, or `-c` for llama-server (the whole `-c` when it has
   several slots, or `--parallel 1`). With several backends the warning names
   the backend (``warning: backend `small`: …``). The command goes on, with
   exit code 0. `run` and the other commands that start a task print the same
   line once on standard error, for the backend that runs the task only, and
   contact no other; for an Ollama whose context the probe could not read,
   again after the first reply from the model, when it is loaded, if it is
   too small. [Your model](../model.md) says what an engine needs.
6. The store: free, in use by another runtime and which, recovery pending, or
   not created yet.
7. **The machine view:**
   - `admission: ready (<taken> of <limit> slots taken)`.
   - `admission: not yet used (no runtime of yours has taken a slot)`: the
     registry's directory is not there yet. It counts as ready, and `status`
     makes nothing in the registry: a read command only reads.
   - `admission: unavailable (<reason>)`: the registry's directory cannot be
     used, judged from its metadata, so executions go on unadmitted; the first
     slot taken decides for real.
   - A line for each runtime of yours that is running (it holds a slot or an
     engine gate) or waiting (`waiting for a free slot: 2 of 2
     (admission_slots) taken by runtimes <pids>`), with its pid, since when,
     its task and its data directory.
   - An `engine gate <url>: 1 of 1 in flight (runtime <pid>); waiting: runtime
     <pid>` line for each endpoint whose gate is held or waited for.
   - `registry: n stale entries` where a crash left some.

   [Running several tasks](../several-tasks.md#the-details) explains them.
8. The warnings and notes that belong to no line above (a data directory inside the
   temporary directory, the `xcrun` cache of macOS, the shipped exclusion patterns that
   a list of yours leaves out, a task that began under another configuration); then
   the configuration file and the engine version; then each clause by letter and word
   with its state and primitive, and beside them `clause C cpu`, the CPU part of clause
   C, which is never part of the tier ([Host tools](./host-tools.md#the-cpu-share));
   then the interpreters; the declared host tools; the configured servers with their
   tools (`status` starts each server to list its tools, and stops it again, so a
   server with effects of its own, a lock or a write, sees one more start; with no data
   directory yet no server is started: `servers: not started (no data directory
   yet)`, and the tools each declares are listed as declared); the running and pending
   tasks, and the tasks that were created and not started.

With `--json`: row `status`.

**Refused**

- A configuration that does not load: `status` still opens with `ready: no
  (configuration_invalid)`, then ends with the error as every command does,
  exit code 1. Under `--json` the one document is the error with `ready`,
  `reason` and `next` beside it.
- A store written by a newer mimlys, with the reason.

### `status --storage`

`mimlys status --storage`

Show what the data directory holds instead of the runtime's status. Read-only;
[Storage](./storage.md) explains the numbers.

**Prints**

- The store's path, its filesystem and whether it can reflink.
- The bytes by kind: working trees, snapshot objects (exclusive and shared),
  blobs, interpreters, database and WAL, temporary.
- The tasks that hold the most (ten in text, all in JSON), each with state, age
  and what deleting it frees.
- The demos a stopped `mimlys demo` left (the next demo removes them) and the
  demos kept with `--keep` (nothing but you removes them), each with its path
  and size.
- With `--json`: row `status --storage`.

## `model probe`

`mimlys model probe [<backend>]`

The fitness probe: one small scripted task against the real model, to learn
whether it **acts** on this machine. [Your model](../model.md#is-this-model-appropriate-mimlys-model-probe)
says what it asks, how it judges and what the classes mean. Without a name,
every local backend is probed, `default` first, one after the other; each
remote one is left out with a line that says so and how to probe it. This
section is about the command.

- A remote backend is probed only when you name it, with
  `policy.remote_backend_allowed`, after a line that says it sends a fixed
  mini-task and nothing of yours.
- It **writes**: while another process holds the store it is refused, naming
  that process. While a daemon holds the store the probe is a request the daemon
  runs, on the store it holds, and the answer is the same; a task that is running
  in the daemon makes it refuse, naming that task (one task runs at a time).
- Its requests take the engine's gate like a task's, and its tools take no
  admission slot. It writes no event into the history of your tasks. A probe a
  crash cut short is removed by the next command that writes.

**Options**

- `<backend>`: a name in `[backends]`.

**Prints**

- The result, with the steps, the model time per step, the transport, the model
  and the date, recorded in `probe-results.json` in the data directory (one
  entry per backend, the latest; written whole and atomically, owner-only). The
  class is `acts`, `incomplete`, `plans_only` or `no_structured_call`;
  `incomplete` and `plans_only` also say how the probe ended
  (`not_finished`, `not_verified`, `asked_user`, `gave_up`) in the detail.
- An engine that cannot be reached is said (`unreachable`) and **not
  recorded**, so that the last measurement of the backend stays.
- The exit code is 0 whatever the class (a class is a measurement), and 1 when
  it could not measure: an engine that did not answer, or a gate that another
  runtime kept for the whole time (`not measured`). Under `--json` the report
  is printed once, with the `error` object beside it.
- Ctrl-C (or SIGTERM) ends the probe within five seconds (LIM-O1): the request
  in flight, or the wait for the gate, is cancelled, what the probe made is
  deleted, **no class is recorded** for the backend it was on, the other
  backends already measured keep theirs, the rest are not probed, one line on
  standard error says so, and the exit code is 0.
- With `--json`: row `model probe`.

**Refused**

- An unknown backend (`invalid_request`, `detail.parameter: "backends"`; the
  message names the configured ones), a remote one without
  `policy.remote_backend_allowed` (`invalid_request`), a record in
  `probe-results.json` that this release cannot read (so it would not be
  replaced), and a backend that cannot be made.
- The store in use: `the store is in use by runtime <pid> since <time>`
  (`conflict`).
- A running task in the daemon that holds the store (`conflict`, naming it).
- An engine that did not answer, or `not measured`: `unavailable`, component
  `model_backend`.

## `run` and `task new`

`mimlys run <goal> [options]`
`mimlys task new <goal> [options] [--hold]`

`run` creates and starts a task, prints its events, and prompts when it waits.
`task new` does the same unless you give `--hold`, which creates the task and
starts nothing: no backend is contacted, so the task is created whether or not
its backend answers. A task's options are those of its creation; the task runs on
a private copy of the scope. [How a task runs](../how-a-task-runs.md) says what
happens next.

**Options**

- `--scope DIR`: the project directory; the current directory, or a fork's
  source scope, by default.
- `--profile NAME`: a profile of the policy; the policy's default profile by
  default.
- `--grant KIND:SCOPE`: an extra grant within the ceiling (`tool:write_file`,
  `host_tool:cargo_test`, `network:example.org:443`); repeatable.
- `--steps N`: the step budget, within the ceiling.
- `--deadline D`: the deadline, counted from now.
- `--completion-check JSON`: `{"tool": NAME, "arguments": {...}}`.
- `--plan-first`: the model must plan before it acts or completes (it may ask
  you first), and you approve the plan before anything acts. The plan is
  printed, and at a terminal you are asked to approve, reject with a note, or
  cancel ([Plan first](../how-a-task-runs.md#plan-first-you-approve-the-plan-before-anything-acts)).
- `--effort quick|standard|deep`: the level, a budget and never a permission
  ([Effort levels](./configuration.md#effort-levels)). Without it, `standard`,
  or the level `effort_max` allows if lower; a fork takes its source's.
- `--from-task T`, `--from-snapshot S`: fork. A new task from another task's
  snapshot (its latest by default), with its grants and history. A fork is
  plan-first only when it is given the flag itself.
- `--detach`: return when the task is running and leave it to a daemon. The
  line it prints says how to follow, pause or cancel it. `status` says which
  mode is in force.
- `--hold` (`task new` only): create and start nothing.

**Prints**

- The first line says the level, who chose it, and what the task runs with:

  ```text
  effort    quick (you chose): steps 22, deadline 10m, backend default (qwen2.5-7b-instruct)
  ```

- Then the task's events as they happen, the plan of a plan-first task, and the
  approval card or question when the task waits ([The approval
  prompt](#the-approval-prompt)). Without a terminal the command prints the
  pending item and exits 0.
- With `--json`: row `run`, `task new`.

**Refused** (nothing is created)

- A level with no key (`deep` until `[effort.deep]` is configured), or above
  `effort_max`.
- A backend that does not answer, at every level, with or without `--effort`,
  unless `--hold`: the backend's name and the reason are said (`unavailable`,
  component `model_backend`).
- No backend named `default` (`invalid_request`).
- `--effort` with another name is a usage error (exit code 2); a `--scope` that
  is not an existing directory, a part of the scope that cannot be read or a name
  in it that is not valid UTF-8 (naming the path), a malformed `--grant`,
  `--deadline` or `--completion-check`, `--from-snapshot` without
  `--from-task`, a scope larger than the workspace's size or file limit (LIM-W1, LIM-W2), and a scope
  inside the data directory or one that contains it: `invalid_request`.
- `--from-task` of a task that has not ended and is not halted (running, waiting,
  paused, created): `state`.
- `--from-snapshot` of a promotion's backup, which holds only the project's
  changed paths: `invalid_request`.
- A scope that overlaps one another task holds: `conflict`, with `detail.with`.
- A grant the ceiling does not allow: `denied`.
- `--detach` with no daemon: refused before anything is created
  (`invalid_request`).
- Without `--hold`, when this process may not run a second task (no daemon): `conflict`,
  naming the holder.

## The `task` commands

A `<task>` is written as [above](#a-task-and-a-duration). A command that the
task's state does not allow is refused with `state`.

### `task show`

`mimlys task show <task> [--arguments]`

Show a task: what it cost, its plan, grants and what it waits for. It is a
reader.

**Options**

- `--arguments`: also print every argument of the pending approval in full
  (sanitized), which the card may have cut.

**Prints**

- The task, state, goal, scope, profile, steps and deadline.
- The links of your project that were left out of the task's workspace, when there were any, in one line: `2 links were left out of the workspace, because they point outside the project: config/shared, data/cache`. Their paths are the links' own, never where they point; past 20 paths the line says how many more there are. `run` and `task new` print the same line when the task is made. There is no `--json` field for it in this release.
- `effort`: the level, who chose it and its envelope.
- `cost`: the steps with both counts named (`7 steps decided; 6 of 22 counted
  against the budget`): the steps **decided** are all the steps the model
  decided, and the steps **counted** are the ones the budget and `steps` count,
  the step that ends a task (`complete`, `give_up`) not among them. After
  `resume --extend-steps` the limit in force is shown. Then the time against the
  deadline, the model time, and the prompt, cached and completion tokens where
  the backend reported them.
- `backends`: every backend and model the steps were decided with, with their
  steps, so that a task whose backend changed its model shows both.
- `context`: whose context budget the task has: `the level's value, N
  characters` or `the backend's (N characters)`. The backend's is read from the
  configuration at every step, so that lowering `context_chars` for an engine
  whose window is too small reaches a task already made, and the level's own
  value is bounded by it. `--json` has the same as `cost.context_chars` and
  `cost.context_source` (`level` or `backend`).
- The plan in force (its version, its steps and when it was made), for every
  task; grants; the pending item. For a plan-first task, whether a plan is
  approved and which version (`gate      plan first; version 1 approved`) and,
  while it waits for its plan, how to decide.
- A `running` task that a daemon has no step to run (its step failed, and
  nothing has handed the task over since) says so: `stalled   no step runs
  this task: <the failure>; it stays `running`, and the next start of the
  daemon recovers it`, and `stalled: {error}` in `--json`. The store's state
  stays `running` and nothing is written for it. The command learns it by
  asking the daemon of this data directory, once, and says nothing of it when
  there is no daemon or one it cannot use.
- A task that an older release left waiting for an approval that was already
  decided prints one line under the state: `its approval was already decided:
  its last write was interrupted (by a release before 0.16). Cancel it: mimlys
  task cancel <task>`. `--json` shows the store as it is.
- A task made by an older release, killed between its record and its snapshot,
  is `created` without that snapshot; the commands that need it say so and name
  `mimlys task cancel`, then `mimlys task delete`.
- With `--json`: the rows `run`, `task new|show|…` and "also carry".

### `task list`

`mimlys task list`

List every task. It is a reader.

**Prints**

- One row for each task: id, state, when it last changed, what deleting it
  frees, and the goal. A task that a daemon has no step to run ends its row with
  `[stalled: <the failure of its step>]` (the store says `running`; see `task
  show`).
- With `--json`: row `task list`.

### `task output`

`mimlys task output <task> [<action>] [--attempt N] [--stdout | --stderr | --result]`

Show what an action produced, whole. The model reads a cut of a long result
and of a long output; mimlys keeps the whole of each for you, and this shows
it. It is a reader: it works while another mimlys process runs a task.

**What the model reads, and what mimlys keeps**

- The model reads at most 4 000 characters (LIM-C2) of what a script or a host
  tool printed to standard output or standard error: the first 3 000 and the
  last 1 000, with the middle left out. It reads at most 8 000 characters
  (LIM-I19) of an external tool's result.
- mimlys keeps the whole of each: a stream's whole text as a file under
  `blobs/` (cleaned of invisible characters and with your configured secrets
  redacted, as the excerpt is, so no secret is on the disk through it), a
  result's in the task's record.
- A tool that printed more than mimlys keeps (a script's `output_bytes`, 1 MiB
  by default, LIM-S4, and the script is ended; a host tool's 4 MiB, LIM-H4,
  which is read to its end and the rest dropped) has a whole copy that is
  itself a cut of what it printed, the first bytes: the index says so and says
  how many it kept (`capture_cut` and `captured_bytes` in `--json`).
- A secret printed over and over can make the cleaned text longer than three
  times that bound (each secret becomes a marker with its name). The stored
  copy is then cut at its bound: the index says that the stored copy is itself
  cut (`copy_cut` in `--json`), and no secret is in it.
- [Storage](./storage.md) says where the copies are and how much they take.

**Options**

- `<action>`: an id, or at least four characters of it. The action is the
  task's latest action that ran unless you name it.
- `--attempt N`: the copy is that of its latest execution unless you give
  `--attempt N`.
- `--stdout`, `--stderr`, `--result`: print that copy alone (the result as
  JSON).

**Prints**

- Without a flag, an index: what the action has, its result, its standard
  output and its standard error, each with its size, whether the model read a
  cut of it, and the flag that shows the whole. The index names the attempts
  the action has, each as it ended (`1 (failed), 2 (succeeded)`), when it has
  more than one, so that what an earlier attempt printed can be
  shown: after a retry, what the first attempt printed is `mimlys task output
  <task> --attempt 1 --stdout`. `--json` always lists them.
- With a flag, that copy alone, exactly as stored, so that it can go through a
  pipe (`mimlys task output <task> --stdout | less`). On a terminal a carriage
  return that ends no line is shown as `\r`, so that no text can hide what
  precedes it on its line (a tool that prints `all is well\r` over a line of
  something else is seen doing it), and the last line is ended. Through a pipe
  the text is exact.
- With `--json`: row `task output`.

**Refused**

- A task that is not found, an action that is not the task's, and an attempt
  the action does not have (`not_found`).
- A prefix of fewer than four characters, or one that several actions share
  (`invalid_request`).
- An action that never ran, and a task with no action that ran (`state`).
- An external tool's standard output or error, which it does not have: its
  result is what `--result` prints (`state`).
- A stream the model read a cut of whose whole copy is not there, because the
  action ran under a release that kept none, or the copy could not be stored,
  or `task delete` removed it (`not_found`); it is said so and never shown as
  if it were whole.

### `task resume`

`mimlys task resume <task> [--extend-steps N] [--extend-deadline D] [--detach]`

Continue a created, paused or halted task. A task that halted for its step
budget or its deadline takes `--extend-steps` or `--extend-deadline`, within
the administrator's ceiling. `completed`, `failed` and `cancelled` are final.

**Options**

- `--extend-steps N`: the new step limit, above the current one and within the
  ceiling (after a halt for the step budget or the deadline).
- `--extend-deadline D`: the deadline becomes D from now, later than the current
  one (same).
- `--detach`: as on `run`.

**Prints**

- The task's events, as `run` follows them.

**Refused**

- A task that is final or not in a state that can resume (`state`).
- A task whose backend is now `remote` under a profile with `external =
  false`: it halts `policy` at once, naming both, and nothing is sent (the same
  at every command that sets a task running again).

### `task pause`

`mimlys task pause <task>`

Pause when the step in flight has finished. A task that waits in a daemon's
line with no step in flight (a recovered task, or one a decision set running
behind another) is paused at once and leaves the line.

**Prints**

- The task, as `task show` does.

### `task cancel`

`mimlys task cancel <task>`

Cancel a task. An action it finds interrupted that cannot be undone is
recorded and named ([When an outcome is unknown](#when-an-outcome-is-unknown)).
A question the task was waiting for is `withdrawn`, and an approval it was
waiting for is `invalidated` with the reason `task_cancelled`, in the same
write as the state. The process exits after the state is persisted.

**Prints**

- The task, as `task show` does.

**Refused**

- A step in flight that does not end within LIM-O19 of the request to stop it:
  `conflict`, and the task is not cancelled. The step ends when it can; then
  cancel again.

### `task prune`

`mimlys task prune [--state STATES] [--older-than D] [--audit] [--yes]`

Delete the finished tasks that match, as `task delete` does for one.
The plan lists them with what each frees and the total; it asks once; then it
deletes each. It never touches a task that has not finished.

**Options**

- `--state STATES`: `completed`, `failed`, `cancelled`, comma-separated; all
  three by default.
- `--older-than D`: only tasks last changed at least this long ago.
- `--audit`: remove the tasks' events and records too; the audit stays without it.
- `--yes`: delete without asking. Without a terminal and without `--yes` it
  deletes nothing.

**Prints**

- A task whose promotion can still be reversed is listed as `kept: promotion
  reversible` and skipped.
- The plan also lists each directory of the data directory's `workspaces` that
  no task refers to (a copy of a scope that a refused creation left) as `no
  task: left by a refused creation`, with its footprint, and removes it under
  the same confirmation. `--state`, `--older-than` and `--audit` do not apply to
  it, and it is removed before the tasks. A directory whose name is not a
  task's, and a link, are never listed or removed.
- A task whose deletion leaves files (`task <id> is deleted; N path(s) could
  not be removed and are left to the next start: …`) is deleted: the run goes
  on, lists its paths, and finishes with exit code 1 and `left` in the report,
  so that a script sees that files remain.
- A task that holds a word a newer release wrote is left alone and named
  (`newer_tasks`; see [Words a newer release
  wrote](#words-a-newer-release-wrote)).
- With `--json`: row `task prune`.

**Refused**

- A state that is not terminal (`invalid_request`), and a duration that does not
  parse.
- A failure: it stops, names the failed task and the tasks it did not touch
  (exit code 1).
- At the first stop signal it sends no other deletion: the deletion in flight
  finishes, the tasks not reached are `untouched`, and it exits with code 1 and
  error kind `interrupted` ([Signals](#task-prune-sends-no-deletion-after-the-first-signal)).

### `task delete`

`mimlys task delete <task> [--audit] [--yes]`

Remove a finished task's workspace, snapshots and outputs after showing what
goes. The task's promotion backups go too, so its promotions can no longer be
reversed with `rollback --promotion`, and the plan says so before it asks. The
audit stays unless `--audit`. A tree of any depth is removed, a
directory a toolchain made read-only included; links are removed, never
followed. The next command that writes finishes what is left.

**Options**

- `--audit`: remove the task's events and records too.
- `--yes`: delete without asking (the only way without a terminal). The plan is
  still printed, but nothing waits for it to be read.

**Prints**

- The plan, then the result. The files are listed in a journal before the rows
  go and every removal is attempted. One that fails is named by its path, the
  exit code is 1 and the message says that the task is deleted: `task <id> is
  deleted; N path(s) could not be removed and are left to the next start: …`,
  naming at most the first ten paths and counting the rest (`and N more`).
  The JSON error lists every path in `detail.paths`.
- With `--json`: row `task delete`.

**Refused**

- A task that has not finished (`state`).

## The decisions: `approve`, `reject` and `answer`

These three go through a daemon when one holds the store. Under a daemon,
`approve`, `reject` and `answer` (and a `grant` or `revoke` that sets a task
running) are recorded at once, and wait in line for the place when another
task holds it: the command says `task <id>: queued behind task <id>, running
since <time>`, and `daemon status` shows the one running and the other queued.
All three accept `--detach`, as `run` does.

### `approve`

`mimlys approve <task> [--note TEXT] [--approval ID | --plan VERSION] [--detach]`

Approve the pending action, which runs at once, or the plan a plan-first task
waits for, which ends the gate.

**Options**

- `--note TEXT`: your own words for the model, at most 500 characters
  (LIM-D2). It reads them as `approval_note`, beside the plan, or after the
  action's result.
- `--approval ID`: answer only this approval request: the `approval_id` that
  `task show --json` gives as `pending_approval.approval_id`, or a prefix of
  four characters or more of any of the task's approval requests, as `revoke`
  takes a grant's.
- `--plan VERSION`: answer only this version of the plan.
- At most one of `--approval` and `--plan`: together, exit code 2.

Without a flag the command means what is pending.

**Prints**

- The task's events, as `run` follows them.

**Refused**

- If what `--approval` or `--plan` names is no longer pending, nothing is
  decided: error kind `state`, exit code 1, and no event is written. That
  happens when a grant from another terminal, or a revoke of a tool grant for
  another tool, asked the request again under a new id (revoking a grant of any
  other kind, such as `network` or `host_tool`, rejects the pending action
  `denied` instead); when a rejected plan was
  replaced by the model's next; or when it names the other kind than the task
  waits for now (`--plan` for a task that waits for an approval, after the plan
  was approved elsewhere). The error carries `detail.state` and the other keys
  ([What an error says](#what-an-error-says)).
- A prefix that no approval request matches (`not_found`), several (`invalid_request`,
  asking for more characters), or fewer than four characters (`invalid_request`).
- A note longer than 500 characters.
- A task that an older release left waiting for a decision already made
  (`state`, naming `mimlys task cancel <task>`; see
  [Upgrading](../upgrading.md)).

### `reject`

`mimlys reject <task> [--note TEXT] [--halt] [--approval ID | --plan VERSION] [--detach]`

Reject the pending action, or the plan a plan-first task waits for. Whether the
task continues or halts follows the profile's `on_reject` (`continue` by
default), unless you give `--halt`. A rejected plan keeps the gate: with
`continue` the model is asked for another, with your note as `rejection_note`.

**Options**

- `--note TEXT`: a note for the model (at most 500 characters).
- `--halt`: halt the task instead of continuing, whatever `on_reject` says.
- `--approval ID`, `--plan VERSION`: as on `approve`; refused, deciding
  nothing, when what they name is no longer pending.
- `--detach`: as on `run`.

**Prints**

- The task's events, or the halt.

**Refused**

- As `approve`.

### `answer`

`mimlys answer <task> <text>`

Answer the pending question. `--detach` is accepted, as on `run`.

**Prints**

- The task's events, as `run` follows them.

**Refused**

- A task that waits for no question (`state`).

## `grant` and `revoke`

`mimlys grant <task> tool NAME`
`mimlys grant <task> host_tool NAME`
`mimlys grant <task> network DOMAIN[:PORT]`
`mimlys revoke <task> <grant>`

`grant` issues a grant within the ceiling (`KIND:SCOPE` works too, as on `run
--grant`). A pending approval is asked again under the new grant set. `revoke`
revokes a grant once the step in flight, if any, has ended (it says that it
waits); from then on no new action runs under it. `<grant>` is the grant's id or a prefix of four
characters or more.

**Prints**

- The grant, and then the task as `run` follows it. Under `--json` the command
  prints the grant and does not follow the task. A `grant` or `revoke` that
  sets a task running goes through a daemon in line, as the decisions do.
- With `--json`: row `grant`, `revoke`.

**Refused**

- `host_read` and `host_write` are reserved and refused, and `tool
  run_host_tool` is refused and points at `host_tool` (`invalid_request`).
- A grant the ceiling does not allow, or a host tool that is not declared.
- A grant prefix of fewer than four characters (`invalid_request`, as for
  `--approval`).

## `events`

`mimlys events [<task>] [--since N] [--follow]`

Show events in order, for a task or for all. It is a reader.

**Options**

- `--since N`: start after this position.
- `--follow`: keep printing new events. Of a task another process runs, it
  polls the store every half second (it takes no lock) and ends when the task
  ends. A task that is `running` while no runtime holds the store is waited for
  five seconds (LIM-O17; the follower says so); if none takes the store in that
  time it says `recovery pending` and ends.

**Prints**

- With `--json`: row `events`.

## `metrics`

`mimlys metrics [--task T]`

Show counts derived from the events and the records. It is a reader.

**Prints**

- **By effort level** (`by_effort.<level>.…`): the tasks by state, the steps, the
  model time and the prompt, cached and completion tokens; for `--task`, the
  task's own level.
- Tasks by state, events by name, rejections by code, denials by reason and by
  grant kind, halts by reason, approvals by decision, the decisions about a
  plan-first task's plan (`plan_approvals_by_decision`, there only when there is
  one; a rejection `plan_required` is counted in `rejections_by_code` under
  `state`, its reason in the event), actions by status.
- The waits: `admission_wait_ms` and `admission_waits` (the executions that
  waited for a slot among your runtimes); `line_wait_ms` and `line_waits` (the
  tasks that waited in a daemon's line, each wait counted when it ends, by the
  task's start or by its leaving the line); `engine_wait_ms` and `engine_waits`
  (the model requests that waited for the engine's gate). With `--task`, for
  that task; without, over all tasks.
- The context and model measures.
- A rising rejection rate is a defect of the interface the model is given (its
  tool definitions, the instructions, the transport): investigate it, do not
  tolerate it as noise.
- With `--json`: row `metrics`.

## `rollback`

`mimlys rollback <task> [--snapshot S]`
`mimlys rollback <task> --promotion P [--yes] [--overwrite-edited]`

The first form restores the workspace to a snapshot (the latest by default).
The second reverses a promotion from its backup: it lists the paths it will
restore and asks. It takes an `applied` promotion, and a `failed` one whose own
restore from the backup failed (the message of that failure names this
command); once, never twice. It writes to your project.

**Options**

- `--snapshot S`: the snapshot, by id or four characters or more.
- `--promotion P`: reverse this promotion; it excludes `--snapshot`.
- `--yes`: reverse without asking (the only way without a terminal). Needs
  `--promotion`.
- `--overwrite-edited`: also overwrite paths edited since the promotion. Needs
  `--promotion`.

**Prints**

- The first form: the snapshot it restored to.
- The second: the paths it will restore or remove, and the paths edited since
  the promotion. Without a terminal, and without `--yes`, it changes nothing and
  says so (exit code 0); with `--json` it prints `{"plan": …, "reversed": false}`.
- With `--json`: row `rollback`.

**Refused**

- A promotion's backup as `--snapshot`: it holds only the project's changed
  paths, so it is refused (`invalid_request`) and names `rollback --promotion`.
- A path edited since the promotion. At a terminal you are asked, after the
  first confirmation, whether to overwrite the edited paths. Without a terminal,
  or under `--json`, only `--overwrite-edited` allows it; otherwise the reversal
  is refused (`conflict`, `detail.paths`), and so it is when you answer no.
- A snapshot or promotion that does not match (`not_found`), or matches several
  (`invalid_request`).

## `promote`

`mimlys promote <task> [--yes] [--summary] [--patch]`

Diff the task's workspace against its base, refuse conflicts, back up, ask,
write. It writes to your project. [Promoting the result](../how-a-task-runs.md#promoting-the-result)
walks through it.

**Options**

- `--yes`: apply without asking (the only way without a terminal).
- `--summary`: list the changes without the text diffs.
- `--patch`: print a unified patch and write nothing. It is a reader, and it
  excludes `--yes`.

**Prints**

- The changes and, without `--summary`, their diffs; then the question. Without
  a terminal, and without `--yes`, it writes nothing and says so (exit code 0).
- With `--json`: row `promote`. `promote --patch` prints the plan alone.

**Refused**

- A conflict with the project: `conflict`, with `detail.paths`.

## `runtime reap`

`mimlys runtime reap`

Remove the registry's stale entries and list them: a runtime of yours that
ended without returning its slot or its engine gate, or a file there that
cannot be used. Every runtime that takes a slot does the same first. It opens
no store, works while other runtimes run, and creates nothing when there is no
registry yet. The registry is the small directory under your runtime directory
where your runtimes find each other ([Running several
tasks](../several-tasks.md#the-details)).

**Prints**

- The entries it removed. With `--json`: row `runtime reap`.

## The `daemon` commands

The daemon holds the store and runs the tasks of every client of yours in one
line. [Running mimlys as a daemon](../running-as-a-daemon.md) says how it
behaves, and how it differs from running embedded. This section keeps what each
command takes, prints and refuses. Linux, macOS and Windows have them all.

### `daemon start`

`mimlys daemon start [--foreground]`

Start the daemon of this data directory. It detaches (a session of its own on
Linux and macOS, a process with no console window and a process group of its
own on Windows; its standard streams closed once it listens) and returns when
it answers. It exits by itself after `[runtime] daemon_idle` with no client and
no task running, queued or waiting for you. Its log is `logs/daemon.log` under
the data directory (10 MiB, five rotated copies).

**Options**

- `--foreground`: keep it attached, for a service manager.

**Prints**

- `the daemon (pid N) started (mimlys V), serving at SOCKET`, once it answers.
  It waits for that up to two minutes (LIM-O23): the daemon opens the store,
  recovers and probes its worker before it listens. If a daemon already runs,
  it says `the daemon (pid N) is running already (mimlys V), at SOCKET`, and the
  command succeeds. With `--json`: row `daemon start`.
- Under `[runtime] serve = "on_demand"` (the default is `manual`) the first
  command that finds no daemon starts one, says so once with its pid, and goes
  through it.

**Refused**

- A start that fails says so, and the command does not run embedded. It has the
  kind its own process gave (`invalid_request` for a configuration it could not
  load, `denied` for a place it refuses), and `unavailable` with
  `detail.component: "daemon"` only when the process ended without saying one.

### `daemon stop`

`mimlys daemon stop`

Pause the running tasks at their next boundary and end the daemon. Nothing
resumes by itself.

**Prints**

- While it waits for an action that cannot be undone, which action of which task
  and until when at the latest, and again when the wait is over.
- Each task it paused and each task that waited in line, with how to resume it.
  A task that waited in line with no step in flight is paused at once and is
  listed among the paused.
- Each task it could not pause because no step ran it (its step failed, and
  nothing has handed the task over since: it is `running` in the store, and the
  command does not wait for a pause that no step will take), apart from the
  paused ones, with its id, the failure of its step and that the next start
  recovers it.
- It says that the daemon stopped only when the store's lock is free. A daemon
  that took the store meanwhile is stopped too, and named.
- With no daemon, and a store held by a command that runs embedded, it says that
  no daemon is running, names the command's process, and ends in success.
- With `--json`: row `daemon stop`.

**Refused**

- If the store is still held two minutes after the first daemon answered the stop
  (one wait, not one for each daemon), the command fails (`unavailable`,
  component `daemon`), names the process that holds it where that can be read,
  and lists what was paused. With no daemon answering while a daemon holds the
  store (one that is starting, or has not placed its socket) it waits the same
  way, stops that daemon if it comes to answer, and fails the same way if it
  does not.

### `daemon restart`

`mimlys daemon restart`

A stop (if the store stays held, the command fails and starts nothing), a start,
and the resumption of exactly the tasks the stop paused.

**Prints**

- The resumed tasks, by name; then the tasks that waited in line put back in it,
  in their order, each by name (`task <id> is back in line, behind task <id>`).
- A task the stop found stalled, after the start's line and before the
  resumptions: `task <id>, stalled before the restart, is now <state>`, with the
  state read from the store after the start, in the words `task show` uses
  (`halted: recovered after a restart; resume to continue`, or `running` under
  `recovery.auto_resume`). It is not resumed by the restart.
- A task the start drove and whose step failed again, read as `task show` reads
  it (the record, and the daemon's own list of the tasks no step runs): `task
  <id>, stalled before the restart, is now running, and stalled again: no step
  runs it (<failure>); it stays `running`, and the next start recovers it`.
  A state that cannot be read is said on standard error, naming `mimlys task
  show <id>`.
- A daemon that ended any other way leaves its queued tasks `created`, and
  `status` lists them (`not started`).
- With `--json`: row `daemon restart`.

**Refused**

- As `daemon stop`: a restart that failed is the stop's report, with `restarted:
  false`.

### `daemon status`

`mimlys daemon status [--log [LINES]]`

Show the daemon of this data directory. It looks once and waits for nothing: the
connection and each answer are bounded by two seconds.

**Options**

- `--log [LINES]`: also the last lines of its log; 20 without a number.

**Prints**

- The daemon's process, version, uptime, socket (a named pipe on Windows) and
  configuration hash, and whether this file differs from it.
- Its clients (counted as client processes, by their pid, with the connections
  they hold beside them), the tasks it holds (running, queued behind which task,
  waiting for you), each stalled task (a `running` task that no step runs,
  because its step failed) with its failure and that the next start recovers it,
  in the words `daemon stop` uses, the idle exit (`after N s with nothing to do`
  or `never`) and its log.
- A daemon that holds the store and does not answer is named as starting or
  ending, with its pid; the exit code is 0. `status` names it the same way.
- With `--json`: row `daemon status`.

## The `toolchain` commands

Host tools run under the read set that `toolchain list` shows. `grant` and
`revoke` are for Windows, where the worker's container needs a read permission
on a toolchain directory; elsewhere nothing is needed and the command says
so. [Host tools](./host-tools.md#windows) explains the permissions.

### `toolchain list`

`mimlys toolchain list`

Show the read set that host tools run under and each declared tool's paths. It
is a reader.

**Prints**

- On Windows, whether each path carries the container's permission, and one
  line, `per-task entries on N task(s)`, for the permissions each task's
  workspace carries.

### `toolchain grant`

`mimlys toolchain grant <path> [--yes]`

Windows: add, after asking, the worker container's read permission on a
toolchain directory, recorded for exact reversal.

**Options**

- `--yes`: apply without asking. Without a terminal and without `--yes` nothing
  is changed and the command exits 0, with the reason `not_confirmed`.

**Refused**

- A read path that is the data directory, inside it or above it, or one the read
  set refuses (`invalid_request`).

### `toolchain revoke`

`mimlys toolchain revoke <path> [--yes]`

Windows: remove, after asking, the permission that `toolchain grant` recorded.

**Options**

- `--yes`: remove without asking. Without a terminal and without `--yes`
  nothing is changed and the command exits 0, with the reason `not_confirmed`.

**Prints**

- A directory that holds no entry is left untouched, and the command says so:
  `applied: false` with `reason: no_entry` in `--json`.

**Refused**

- A directory that mimlys itself needs (its own directories, the worker's
  and an interpreter's), and a path that is not a directory (`invalid_request`).

With a daemon running, `grant` and `revoke` are requests the daemon runs, never
refused for the store's lock: the daemon's process, which is yours, writes the
permission and the record, and the tasks that start after it see it. With none
running they run embedded and start none, even under `serve = "on_demand"`.

### `toolchain revoke --all`

`mimlys toolchain revoke --all [--yes]`

Windows, before an uninstall: remove every permission the container holds
(mimlys's own directories and the declared read paths included, found by a
bounded scan if the record lost them), remove the per-task entries of every task
(found on disk), and delete the container profile and the record. Elsewhere
nothing was changed outside the data directory and the command says so.

**Options**

- `--yes`: remove without asking.

**Prints**

- With a daemon running (Windows) the daemon stops first, as `daemon stop` does
  (the plan says so before it asks), because the permissions it runs its tasks
  under are what the command removes; it ends after the answer, and `mimlys daemon
  start` starts it again and applies mimlys's own entries again.
- The command then waits for the store as `daemon stop` does: a daemon that took
  the store meanwhile is stopped too. A store still held when the wait ends fails
  the command as it fails `daemon stop`, with the permissions it removed
  reported all the same.
- With `--json`: row `toolchain revoke --all`.

**Refused**

- A path with `--all`: a usage error (exit code 2).
- No terminal (or `--json`) and no `--yes`: refused, and nothing is changed
  (`invalid_request`).

## The `interpreters` commands

### `interpreters list`

`mimlys interpreters list`

Show the configured interpreters and whether they are installed. With `--json`:
row `interpreters list`.

### `interpreters install`

`mimlys interpreters install <language> [--from FILE]`

Verify by hash and install an interpreter build. Without `--from` it downloads
the shipped build, within two minutes, retried three times on a transient
failure. [Configuration](./configuration.md) explains interpreters.

**Options**

- `--from FILE`: install a local module file instead of the download.

**Refused**

- A language that is not configured (`invalid_request`), and a module larger than
  64 MiB (LIM-S5).
- `--from FILE` with a file that is not the pinned build, or that is too large:
  `invalid_request`.
- A download that still fails, or whose file is not the pinned build:
  `unavailable`, component `download`. `--from FILE` is the remedy.

With `--json`: row `interpreters install`.

## The approval prompt

The prompt is rendered by the runtime from the canonical action, never by the
model or a tool. Every external string is quoted; invisible characters are
removed with a notice; the model's `reason` is shown separately and marked
untrusted.

- `a` approves. The action runs under the grants in force at that moment.
- `r` rejects, with an optional note the model sees as user text. Whether the
  task goes on or halts follows the profile's `on_reject`, and the card says
  which: `[r]eject (the model proposes again)` or `[r]eject (and halt: this
  profile's on_reject)`.
- `h` rejects and halts the task, with an optional note.
- `g` issues a grant. The pending request is withdrawn and shown again under the
  new grant set, because an approval binds to one action and one grant set. A
  grant is not a decision, and names nothing.
- `v` prints every argument in full, sanitized, and asks again; `mimlys task
  show <task> --arguments` prints the same from another terminal.

A key at the card (`a`, `r`, `h`) answers **the request the card showed**, and no
other. If the request was asked again while you read it, or decided from another
place, the key decides nothing.

- When a card waits for the same action again, the prompt says one line (`the
  request was asked again: here it is as it stands now`; for a plan, `the plan
  was replaced: here is the new one`) and shows it.
- Otherwise (the other place decided it, or the card that waits is another
  action's) it says one line first, `your key decided nothing: that request is
  no longer pending` (for a plan, `…: that plan is no longer pending`), and shows
  the card that waits or follows the task. It never says who decided.

The card names every argument, the declared destinations and the paths first,
then the others, the shortest value first. Each value has its own share of the
card after the fixed lines and the model's reason, and a value that is cut says
how many characters are missing: `… (120 more characters)`. An argument name
that is not a plain identifier is shown quoted and sanitized. An action whose
argument names cannot all be named within the card's bound is refused before it
is recorded (`denied`, reason `arguments_do_not_fit`).

An approval of a host tool carries one more line, `Tier`, with the tier in
force and any best-effort clause the administrator accepted, so the confinement
the tool runs under is on the screen with the command.

Without a terminal the prompt is not shown: the command prints the pending item
and exits 0; `approve`, `reject` and `answer` continue the task from another
invocation.

## The plan prompt

`run --plan-first` (and any command that follows a plan-first task) shows the
plan the task waits for in the same fixed template, with the steps each on a
line of its own, quoted and sanitized, and reads one of:

- `a` approves; `n` approves with a note, which it asks for (at most 500
  characters, LIM-D2).
- `r` rejects, with an optional note the model reads as `rejection_note`.
  Whether the task asks the model for another plan or halts follows the
  profile's `on_reject`, and the card says which.
- `h` rejects and halts the task `approval_rejected`.
- `c` cancels the task.

Without a terminal the command prints the plan and says how to decide (`mimlys
approve <task> [--note TEXT]`, or `mimlys reject <task> --note TEXT`), and
exits 0. A stop signal at the prompt leaves the task waiting, as at an
approval, with a line that says so.

## When the reader of the output goes

A pipe whose reader has gone (`mimlys events <task> | head -1`) is not an error
of the command. The command stops writing, says nothing about it, and ends with
the exit code its own work earned: 0 for a reader of the store (`events`,
`status`, `task show`, `task list`, `metrics`, …), 1 for one that failed, as
without the pipe. It never panics and never prints a "broken pipe" line on
standard error.

- **A command that does work does it all.** `mimlys run … | head -1` goes on to
  the end of its task, with its output dropped, and ends with the code the task
  earned: a closed pipe is not a stop signal, and it never leaves a task half
  run. To stop a task, stop it ([Signals](#signals)).
- **`events <task> --follow` ends.** On Linux it asks its standard output between
  its polls, so that it ends within half a second of the reader going, also when
  the task has nothing more to say, and also with `--json`, which writes nothing
  until the end. On macOS and Windows it learns that the reader has gone from a
  write that fails, so that a follower with nothing to write goes on until the
  task ends or it has a line to write.
- **Any other failure to write** (a full disk, an I/O error) is not a reader that
  has gone: it is said once on standard error (`error (internal): cannot write to
  standard output: …`), the rest of the output is dropped, and the exit code is 1
  even when the work succeeded.

Lines on standard error stay there, and the same rule holds for them: a command
whose standard error has been closed (`mimlys … 2>&1 | head -1`, or a pipe whose
reader has gone) does not panic. A line it cannot write (an error line, a
warning, a note) is dropped, nothing else is said of it, and the command ends
with the exit code its work earned: 1 for a command that failed, 0 for one that
succeeded and only had a warning to say. A closed standard error is never a
reason for a different code.

## Signals

Ctrl-C, SIGTERM on Unix and, when this command drives the task itself, closing
the terminal (SIGHUP on Unix, the console's close on Windows) are stop signals.
Under a daemon, closing the terminal ends only the command, and the task goes on
in the daemon. What a signal does depends on what the command is doing.

### At a prompt

At an approval or question prompt, a stop signal ends the wait: `mimlys run`
exits 0 within five seconds (LIM-O1), the task stays `waiting_user`, and one line
on standard error says what to do next:

```text
stop signal: <task> is still waiting for your approval; decide later with mimlys approve <task> or mimlys reject <task>
```

For a question it names `mimlys answer`. A decision typed at the moment of the
signal is not applied. The usual state line of the command is printed on
standard output.

### The first signal, while a step runs

The first signal asks for a pause. Three things follow at once:

- The step in flight **starts no new action.** If its model request returns and
  proposes an action, the action is closed `cancelled` without starting (nothing
  ran, so the record is exact), its observation says that your stop signal came
  before it began, and the task pauses. This holds for every action, also for one
  that needs no approval.
- **No new step begins.** A step that would begin after the signal ends at once,
  without a model request, and the task pauses.
- The task pauses when what is in flight has finished.

The check and the start are safe against a signal: the step looks at the request,
records the action as running, and looks again before the call. An action is
either not begun (a signal that came before the record is seen by the second look,
and the action is closed without a call) or it is recorded as running when the
process looks at what is in flight, and the process then waits for it or
interrupts it by its kind, as described below. The signal itself never waits.

A wait made before anything is sent (the check of an external tool's definition
just before its call, and the wait for its server to be started again if it died
since that check) ends at this first signal too: the action is closed as not
begun, `cancelled` with the same observation, whatever the tool does. Nothing was
sent, so nothing is unknown, and the task pauses (it never halts as
`tool_unavailable`).

The first signal says which pause it is. With a step in flight:

```text
stop signal: the task pauses when the step in flight has finished (press Ctrl-C again to cancel it)
```

With no step in flight (the task is between two steps), the pause is applied at
once, and the line says so:

```text
stop signal: the task pauses now: no step was in flight
```

If the task has already ended, or was deleted, when the signal reaches it, no
pause line is printed and a further signal does nothing; the command reports how
the task ended.

### What can be undone is interrupted

A step still running four seconds after the signal (LIM-O1, five seconds, less
one) has what can be undone interrupted: its model request, a read, a write
inside the workspace (its changes are rolled back). The process says so once the
step has ended and the task is paused, never before:

```text
the step was still running 4 seconds after the stop signal, so it was interrupted; the task is paused
```

When the step had written changes that were rolled back, the line says it: `...,
so it was interrupted, and its workspace changes were rolled back; the task is
paused`.

The line is said only when the step it is about ended interrupted. A step that
finished by itself while the grace passed (its action was done and only the
store's writes were left, on a slow disk) is not said interrupted: nothing of it
was, the task pauses at the next boundary, and the action is `succeeded`.

### What cannot be undone is waited for

An action that cannot be undone is never interrupted by the first signal: an
external write, a host write, an external read that is not repeatable. The
runtime undoes none of them, so an interruption would leave what they did
unknown. The process says why it waits, in words for the action:

```text
waiting for <tool> to finish: it changes something outside this machine and cannot be undone; press Ctrl-C again to interrupt it anyway
waiting for <tool> to finish: it changes files outside the task's workspace and cannot be undone; press Ctrl-C again to interrupt it anyway
waiting for <tool> to finish: it has sent a request outside this machine that cannot be taken back; press Ctrl-C again to interrupt it anyway
```

The first line is an external write, the second a host write, the third an
external read that is not repeatable. If mimlys cannot tell whether an action is
in flight it waits too, and says so: `waiting for the action in flight to finish:
mimlys cannot tell whether it can be undone; press Ctrl-C again to interrupt it
anyway`.

The wait ends when the action ends by itself, or at its own deadline (60 seconds
for an external tool unless the declaration says otherwise; a host tool's
`timeout_ms`). If the deadline ends it, what it did is unknown ([When an outcome
is unknown](#when-an-outcome-is-unknown)), and the task halts instead of pausing.
Otherwise the task pauses.

### The second signal

A second signal interrupts that action anyway (`stop signal: interrupting <tool>
although it cannot be undone`). With no such action in flight it cancels the
task (`stop signal: cancelling the task, and stopping the step in flight`).

### A signal while a request is in flight

A request that starts a task can take long when the scope is large: it copies
it. There is no task to pause yet, so the first signal is said at once, and
taken when the task exists: it pauses at its first boundary, never running on
unasked.

```text
stop signal: the task is being created; it pauses as soon as it exists (press Ctrl-C again to leave now)
```

The commands that continue a task say `the request is being handled; the task
pauses as soon as it is started`.

Every command that sends a request that changes something listens while it is
in flight: `run`, `task new`, `demo`, `task resume`, `approve`, `reject`,
`answer`, `grant`, `revoke`, `task pause`, `task cancel`, `task delete`, `task
prune`, `promote` and `rollback`, also with `--detach` and `--hold`, embedded or
served. A command that follows no task (`task cancel`, `task pause`, `task
delete`, `promote`, `rollback`, `--detach`, `--hold`, and `grant` and `revoke`
with `--json`) says only what is true:

```text
stop signal: the request is being handled (press Ctrl-C again to leave now)
```

`grant` and `revoke` follow the task they change, a running one included (not
under `--json`), so their first signal is the task's own: the task pauses. For a
task that is running, whose request waits for the step in flight, the line says
so:

```text
stop signal: the request waits for the step in flight; the task then pauses (press Ctrl-C again to leave now)
```

A signal that came just before the request was sent is said when it is sent, and
is the first. The commands that only read (`status`, `task show`, `task list`,
`events`, `metrics`) have nothing to leave, and a stop signal ends them.

### `task prune` sends no deletion after the first signal

The deletion in flight finishes, and a signal that comes between two deletions
stops the run before the next. The tasks not reached are `untouched` in its
report, and it exits 1 with the error kind `interrupted` (no `detail.request`:
nothing was left in flight). Its first line is said once for the whole prune:

```text
stop signal: the deletion in flight finishes and no other task is deleted (press Ctrl-C again to leave now)
```

A signal that comes between two deletions says no line of its own: the closing
message says that a stop signal stopped the prune. A signal during the last
deletion leaves nothing unreached, and the prune ends as it would have (exit
0). A deletion cannot be undone, so a Ctrl-C that meant to keep the tasks keeps
them. A second signal while a deletion is in flight leaves at once, as below.

### A second signal while a request is in flight

A second signal while the request is still in flight ends the command at once,
within five seconds (LIM-O1), with exit code 1, and says so. **Under `--json` it
writes one document first,** error kind `interrupted`, whose message is the line
it says on standard error and whose `detail.request` is the id the request was
sent under (the `request_id` of the events it wrote, when it took effect):

```json
{"error": {"kind": "interrupted", "message": "stop signal: leaving now; ...", "detail": {"request": "<id>"}}}
```

A closed standard output does not stop the command from leaving.

What it leaves depends on how far a task's creation had come, and a task is there
only whole: its record, its grants, its events and the snapshot it starts from
are written together, or not at all.

- **With no daemon,** the command's own process is the one that ends. If the
  creation had not yet been recorded, there is no task, and what is left is what
  a refused creation leaves: the copy of the scope that no task claims in the data
  directory (`mimlys task prune` lists it as `no task: left by a refused
  creation` and removes it, and nothing removes it unasked) and, if the copy had
  been snapshotted, snapshot files that the next command that writes undoes. If
  the creation had been recorded, the task is there, with its starting snapshot:
  `created`, or `running` and recovered by the next command that writes, as is
  any task a process left running.
- **With a daemon,** the daemon goes on with the request, and `mimlys task list`
  shows the task once it exists.

## When an outcome is unknown

An action that cannot be undone, and whose end mimlys decided rather than the
tool, has an unknown outcome. That is the case when it was interrupted by a
second signal, when it reached its deadline or a resource limit, when its worker
died, and when the connection to its server was lost after the call was sent.
The action's status is then `unknown` (never `failed` or `cancelled`, which would
say that nothing happened), nothing is restored, and the task is `halted` with
`unknown_outcome`. The model is not asked to try again. The action is named, in
the text and in `unknown_actions` of the JSON, so that you can check what it did
before you resume:

```text
outcome unknown: action <id> (<tool>, <effect>) did not finish by itself and cannot be undone; check what it did before relying on it
```

`unknown_actions` lists such an action for the whole life of the task, a resume
included: resuming does not tell what the action did. A workspace write that
reaches its deadline is not in this case: it is `failed` and rolled back.

`mimlys task cancel` ends a task `cancelled` as asked; an action it finds
interrupted that cannot be undone is recorded and named in the same way.

## JSON output

`--json` prints one value on standard output. Field names are part of [the
contract](../maintainers/contract.md). A field marked `?` is left out when it has
no value; a field with no `?` is always there, and is `null` when its value is
unknown. Each command has one row; the shapes the rows share are under the
table.

| Command | Value |
|---|---|
| `run`, `task new\|show\|resume\|pause\|cancel`, `approve`, `reject`, `answer` | `{task, pending_approval, pending_question, plan, grants, unknown_actions, waiting?, stalled?, effort, cost}`: the task document, [below](#the-task-document) |
| `task list` | `[{task_id, goal, state, created_at, updated_at, footprint, stalled?}]`; `footprint` is the object that the row "also carry" gives; `stalled` is `{error}`, the failure of the step, and only on a task that a daemon says no step runs (the store's `state` stays `running`) |
| `grant`, `revoke` | the grant: `{grant_id, task_id, kind, actor, session, os_user, issued_at, status, valid_until}` (`kind` is `{kind: tool \| host_tool \| network \| …, …}`; `status` is `active`, `revoked` or `expired`; `valid_until` is null for a grant with no expiry) |
| `events` | `[{position, record: {event_id, at, actor, …, task_id, step_id, action_id, policy_hash, event, …}}]` |
| `metrics` | `{tasks_by_state, events_by_name, rejections_by_code, denials_by_reason, denials_by_grant_kind, halts_by_reason, approvals_by_decision, plan_approvals_by_decision?, actions_by_status, admission_wait_ms, admission_waits, line_wait_ms, line_waits, engine_wait_ms, engine_waits, context: {measured_steps, context_chars_avg, prefix_ratio, compression_ratio, over_budget_steps, compressed_steps, dropped_steps, model_ms_avg, prompt_tokens, completion_tokens, cached_tokens, chars_per_prompt_token}, by_effort?}`; `by_effort` is `{quick?, standard?, deep?}`, each `{tasks_by_state, steps, model_ms, prompt_tokens, cached_tokens, completion_tokens}`, only for a level a task is at (a task recorded without a level is `standard`); with `--task`, the task's own level alone |
| `status` | `{ready, reason?, next, effort, store, version, backends, tier, clauses, unavailable_clauses, created?, cpu?, running, pending, mode, daemon?, data_dir, data_dir_in_temporary_directory, xcrun_cache_missing?, outside_sweep_unavailable?, permissions_migration_pending?, config, engine_version, interpreters, servers, host_tools, read_set, dependency_step_read_set_extra, recovered, machine}`: [below](#the-status-document) |
| `demo` | `{demo_dir, kept, task_id, outcome, promoted, patch}`; `outcome` is `completed`, `rejected`, `halted`, or `stopped` when a stop signal ended it: one document, and nothing else on standard output |
| `init` | `{path, engine, url, model, look, models_listed, interpreter, probe}`; `engine` is `llama-server`, `ollama`, `other` or `none`; `url` and `model` are null for "none yet"; `look` is `not_asked`, `no_answer` or `answered`, and `models_listed` is the list of models it gave when `look` is `answered`, and null otherwise; `interpreter` is `installed`, `present` or `skipped`; `probe` is the class `model probe` records, `unreachable` when the engine did not answer the probe, or `skipped` |
| `model probe` | `{probed: [{backend, class, detail?, steps, model_ms_per_step?, transport?, model?, at}], left_out: [{backend, host?}], not_measured: [{backend, reason, class?}], stopped: null \| {backend, not_probed: [name]}}`; `probed` is in the order probed, each entry the record written to `probe-results.json` with its backend's name (`detail`: how an `incomplete` or `plans_only` probe ended); `host` is the host of the URL of a remote backend left out, never the whole URL; `class` of a `not_measured` entry is `unreachable` for an engine that did not answer |
| `interpreters list` | `[{language, sha256, module, installed, build}]` |
| `interpreters install` | `{language, module, sha256}` |
| `task show` (and `run`, `task new`, …) also carry | `snapshots`, `promotions`, `unreadable?`, `unreadable_kind?`, `rollback_failed?`, `pending_approval.arguments?`, `footprint`: [below](#what-the-task-document-also-carries) |
| `task output` | `{task_id, action_id, execution_id, tool, attempt, attempts: [{attempt, execution_id, status}], copies: [{kind, bytes, cut, source, flag, capture_cut, captured_bytes?, copy_cut, unavailable?}]}`; with a flag, `{task_id, action_id, execution_id, tool, attempt, kind, bytes, cut, source, capture_cut, captured_bytes?, copy_cut, text}` (`result` in place of `text` for `--result`): [below](#the-task-output-document) |
| `daemon status` | `{daemon: {running: true, pid, version, started_at, uptime_secs, socket, config_hash, same_configuration, clients, connections, running_tasks, queued: [{task_id, behind, running_since}], waiting_user, stalled?, log, idle_secs, log_tail}}`; `stalled` is `[{task_id, error}]` and absent when no task is stalled. With no daemon, `{daemon: {running: false}}`. Of a daemon that holds the store and does not answer (it is starting or ending), `{daemon: {running: true, answers: false, state: "starting_or_ending", pid, log, log_tail}}`, exit code 0; `answers` is absent when the daemon answers |
| `daemon start` | `{daemon: {running: true, already_running, pid, version, socket}}`; `already_running` is true when a daemon ran already, and `pid` is null when the system did not give it |
| `daemon stop` | `{daemon: {running: false, pid, paused, queued, stalled?, also_stopped?}}`: [below](#the-daemon-stop-and-daemon-restart-documents) |
| `daemon restart` | `{daemon: {restarted: true, resumed: [task ids], back_in_line: [task ids], stalled?}}`: [below](#the-daemon-stop-and-daemon-restart-documents) |
| `runtime reap` | `{registry, reaped: [{entry, kind, pid, data_dir, since, reason}]}`; `kind` is `slot` or `gate`, and `kind`, `pid`, `data_dir` and `since` are null for a file that could not be read |
| `status --storage` | `{path, filesystem: {name, reflink: yes \| no \| unknown}, bytes: {working_trees, snapshot_objects_exclusive, snapshot_objects_shared, blobs, interpreters, database, temporary, total}, tasks: [{task_id, state, goal, created_at, updated_at, age_seconds, working_tree, snapshot_objects_exclusive, blobs, total}], unreadable_manifests, unknown_records?, demos_left?, demos_kept?}`: [below](#the-status---storage-document) |
| `task prune` | the plan alone, `{tasks: [{task_id, state, age_seconds, footprint, kept?}], no_task: [{name, bytes, reason}], total_bytes, deleted: [], confirmed: false, audit?}`, or, when it went ahead, the outcome: the plan's keys with `confirmed: true` and `freed_bytes`, `failed`, `untouched`, `left: [{task_id, paths}]`, `no_task_removed: [{name, bytes, reason}]`, `no_task_left: [{name, paths}]`, `deleted: [{task_id, footprint}]`: [below](#the-task-prune-document) |
| `rollback` | the snapshot record, or the promotion record when reversing; `{plan, reversed: false}` when a reversal is not confirmed: [below](#the-rollback-and-promote-documents) |
| `promote` | `{plan, applied, promotion?}`; `promote --patch` prints the plan alone: [below](#the-rollback-and-promote-documents) |
| `task delete` | `{footprint, deleted, audit?}` |
| `toolchain list` | `{read_set: [{path, applied}], host_tools: [{name, command, read_paths, network, unavailable}], container}`: [below](#the-toolchain-documents) |
| `toolchain grant`, `toolchain revoke` | `{applied: true, path}` when the permission was added or removed; `{applied: false, reason, path?}` otherwise: [below](#the-toolchain-documents) |
| `toolchain revoke --all` | `{removed: [{path, source, found_by}], failed: [{path, reason}], profile_deleted, record_deleted, per_task_entries?, daemon?}`: [below](#the-toolchain-revoke---all-document) |
| `check` | `{ok, config_path, data_dir, data_dir_in_temporary_directory, config, default_backend, deprecations, external_tools, undeclared_external_tools, short_shutdown_servers, host_tools, host_tools_allow_paths, xcrun_cache_missing?}`: [below](#the-check-document) |
| any error | `{"error": {"kind", "message", "detail"}}` with kind from `invalid_request`, `not_found`, `state`, `denied`, `conflict`, `unavailable`, `interrupted`, `internal`; what each kind says and the keys of `detail` are under [What an error says](#what-an-error-says) |

### The task document

The first row's `task` is the task record: `state` (`created`, `running`,
`waiting_user` with `wait_kind`, `paused`, `halted` with `halt_reason`,
`recovering`, `completed` with `completion`, `failed` with `reason`,
`cancelled`), `counters`, `budgets`, `versions` (the policy hash,
`decision_schema_version`, `event_schema_version`, `action_schema_version`, the
tool-definition hashes, `runtime_version`, the backend, the imported tools),
`scope` and `profile`. The record also has `task_id`, `goal`, `created_at`,
`updated_at`, `deadline`, `pause_requested`, `pending` and, when there is one,
`completion_check` and `forked_from` (a script finds a fork's source through
`forked_from`). A task created with `--plan-first` has `plan_first:
true`, and `plan_approved: <version>` once a plan is approved. A task that
waits for its plan is `state: waiting_user`, `wait_kind: plan`, `pending:
{pending: plan, version}`. The task record and the `task.created` event carry
`effort`.

- `effort` is `{level: quick | standard | deep, chosen_by: user | default |
  fork, envelope: {backend, steps, deadline_ms, context_chars?, recent_steps}}`:
  the level and what the task runs with, every key resolved at creation but
  `context_chars`. `context_chars` is there only when the level sets it: absent,
  the task's budget is its backend's as the configuration has it at each step;
  present, the level's, bounded by the backend's. A task recorded without a level
  reads as `standard`, `chosen_by: default`, with the envelope of its own
  budgets and no `context_chars`.
- `cost` is `{steps_used, steps_decided, steps_envelope, steps_limit,
  elapsed_ms, deadline_envelope_ms, deadline_limit_ms, model_ms,
  context_chars?, context_source?, prompt_tokens?, cached_tokens?,
  completion_tokens?, backends: [{backend, model?, steps}]}`. `steps_used` is the
  steps counted against the budget, `steps_decided` the steps decided, the one
  that ends a task included. Each `limit` is the envelope's, or what `resume
  --extend-steps` and `--extend-deadline` made of it. `context_chars` and
  `context_source` (`level` or `backend`) are in `task show` only: the context
  budget in force as the configuration has it, the same as its `context` line;
  absent for a level that sets none when its backend is no longer configured. The
  tokens are there only where a backend reported them. Each step records the
  `backend`, `model` and `transport` it was decided with, absent in a step
  recorded by an older release.
- `plan` is the plan in force of every task, `{task_id, version, steps,
  created_at}`, or `null`.
- `waiting` is there only for a `running` task whose execution waits for a slot
  or whose model request waits for the engine's gate: `{reason: admission |
  engine, limit, taken, holders: [pid], since, url? (engine)}`.
- `stalled` is `{error}`, only through a daemon that has no step to run the task.
- `halt_detail` of a halt `policy` is `{rule: remote_backend_forbidden, backend,
  profile}`, `{rule: completion_check_refused}` or `{rule: profile_not_in_policy,
  profile}` (the task's profile is not in the configuration). A halt
  `backend_unavailable` of a task whose backend is no longer configured carries
  `{rule: backend_not_configured, backend, configured: [names]}`, and of one whose
  backend is configured but cannot be made `{rule: backend_unusable, backend,
  reason}`, in the view and in the state change.
- `unknown_actions` is `[{action_id, tool, effect}]`: the actions whose outcome is
  unknown (found running at a restart, or an action that cannot be undone and
  that mimlys, not the tool, ended: interrupted, past its deadline or a limit,
  its worker or connection lost). It is empty when none.

### What the task document also carries

- `snapshots: [{snapshot_id, task_id, reason, manifest_hash, bytes, files,
  created_at, action_id, project_root}]`; `action_id` and `project_root` are null
  when the snapshot has none.
- `promotions: [{promotion_id, task_id, backup_snapshot, project_root, files,
  applied_at, reversed_at, state, after?, reason?, restored?}]`; `reversed_at` is
  null until the promotion is reversed, `state` is `applying`, `applied` or
  `failed`, `reason` is there once it has failed, and `restored` is written only
  when `false`.
- `unreadable?`, and `unreadable_kind?` while the task is halted
  `workspace_unreadable`: the path, and the kind of the failure when its cause
  was not a refused permission.
- `rollback_failed`, written only when `true`: the task halted after the
  rollback of its workspace failed, so the workspace was not rolled back.
- While an approval waits, `pending_approval.arguments: [{name, value,
  resolved?}]`: every argument as the card shows it but in full; `resolved` for a
  path parameter.
- `footprint: {workspace_bytes, snapshots, object_bytes_exclusive,
  object_bytes_shared, blob_bytes, promotions}`.

### The pending approval and the pending question

`pending_approval` and `pending_question` are `null` unless the task waits for
that. They are what a program reads to answer you: the same text the card and
the question show, and the ids that a decision names. `mimlys task show <task>
--json`, the first document of `run`, and every command that follows the task
carry them.

`pending_approval`, while the task waits for an approval, is the approval
record ([external design §10.2](../maintainers/external-design.md#102-approval-record-req-apr-004-to-req-apr-006)):

- `approval_id`, `task_id` and `action_id`: `approve --approval` and `reject
  --approval` take the `approval_id` (or four characters or more of it).
- `action_hash` and `grant_set_hash`: the two hashes the approval is bound to.
  It is withdrawn, and asked again under a new `approval_id`, when either
  changes.
- `rendered`: `{lines: [{label, value}]}`, the lines of the card in the order it
  shows them, the labels fixed and every external string in `value` quoted.
- `model_reason`: the model's stated reason, sanitized and bounded, or `null`.
  It is the model's own text and is not to be trusted.
- `arguments?`: every argument in full, as [above](#what-the-task-document-also-carries).
- `requested_at`, and `expires_at` (`null` when the request does not expire).
- `status`: `pending` while it waits (`approved`, `consumed`, `rejected`,
  `expired` or `invalidated` after).
- `decided_at`, `decided_by` (`{actor: "user", session, os_user}`), `note`,
  `halt` and `invalidation` (`action_changed`, `grants_changed`, `grant_revoked`
  or `task_cancelled`): `null` (`halt` is `false`) while it waits.

`pending_question`, while the task waits for an answer, is the question record
([external design §10.3](../maintainers/external-design.md#103-questions-req-apr-010)):

- `question_id`, `task_id` and `step_id`.
- `text`: the model's question, sanitized and bounded.
- `asked_at`, and `expires_at` (`null` when it does not expire).
- `status`: `pending` while it waits.
- `answer`, `answered_by` and `answered_at`: `null` while it waits.

`mimlys answer <task> <text>` answers the one question that is pending; it takes
no id.

### The `toolchain` documents

- `toolchain list`: `read_set` is every path that host tools run under, with
  `applied` true or false where the platform needs a permission on it (Windows),
  and `null` elsewhere. `host_tools` has one entry for each declared tool, with
  `unavailable` the reason it cannot run, or `null`. `container` is `null` where
  the platform needs none; on Windows it is `{profile, sid, entries,
  per_task_entries, migration_pending}`, and `entries` are the recorded
  permissions `[{path, access, source, applied_at}]`.
- `toolchain grant` and `toolchain revoke`: `{applied: true, path}` when it
  changed the permission. `{applied: false, reason}` when nothing was changed:
  `not_needed` on a platform that needs no permission, `not_confirmed` when it was
  not confirmed, and, for `revoke`, `no_entry` (with `path`) when the directory held
  no entry.

### The `status` document

- `reason` is absent when `ready`: `configuration_invalid`, `no_backend`,
  `backend_unavailable`, `model_not_listed`, `daemon_differs` or `store_in_use`;
  `next` is one sentence.
- `effort` is `[{level, configured, allowed, effort_max?, backend, model?,
  steps?, deadline_ms?, context_chars?, recent_steps?}]`, the three levels in
  order. `configured` is false when a task at the level is refused for want of a
  key; `allowed` is false when the default profile's `effort_max` forbids it;
  `effort_max` is the default profile's bound and what sets it; the keys are the
  ones the level sets, shipped or configured.
- `store` is `{state: free | in_use | recovery_pending | absent | lock_untested,
  holder?: {pid, since}}`.
- `backends` has one entry for each configured backend, `default` first: `{name,
  kind, model?, locality, error?, reachable, model_listed, resident,
  decision_transport, transport_reason?, parallel_tool_calls?,
  structured_output, fell_back, detail, context_tokens, context_engine?,
  context_slots?, context_needed_tokens, last_probe}`.
  - `error` is why the backend cannot be used as configured; the probe's keys
    that follow are then absent.
  - `resident` is true, false, or null for unknown; `model_listed`,
    `structured_output` and `detail` are `null` when they have no value.
  - `decision_transport` is `tool_calls` or `envelope`, null while unresolved;
    `structured_output` is for the envelope transport only.
  - `detail` is a fixed word: `model_not_listed`, `timeout`, `transport`,
    `status:NNN`, `response_shape`, `redirect:HOST` for a redirect that was not
    followed, …
  - `context_tokens` is the engine's context length, null when it reports none;
    `context_engine` (`llama_cpp` or `ollama`) is the engine whose answer it was,
    present for an Ollama with an unknown context; `context_slots` is for
    llama.cpp, the slots its `-c` is shared among (`context_tokens` is per
    request); `context_needed_tokens` is null for the fake backend.
  - `last_probe` is null, or the record of `mimlys model probe`: `{class,
    detail?, steps, model_ms_per_step?, transport?, model?, at}`.
- `clauses` maps `filesystem`, `network`, `environment`, `termination`,
  `privilege`, `memory`, `count` to `{state: enforced | best_effort | unavailable,
  reason?}`, with `primitive` when enforced or best effort. `cpu?` is the CPU part
  of clause C: `{state, primitive?, reason?}`; it is never part of the tier.
- `created?` lists the tasks that were created and have not started: held on
  purpose, or left by a daemon that ended before its line started them; it is
  absent when there is none.
- `mode` is `embedded` or `served`. `daemon?`, when `served`, is `{pid, version,
  socket, started_at, uptime_secs}`; of a daemon that holds the store and does not
  answer, `{pid, answers: false, state: "starting_or_ending"}`.
- `xcrun_cache_missing?` and `outside_sweep_unavailable?` (macOS) are the two
  reasons a warning line is printed; `permissions_migration_pending?` (Windows)
  is there only while the migration of the container's permissions is not
  finished.
- `servers` is `[{name, state: running | unavailable | not_started, detail?,
  revision?, server_name?, server_version?, instructions?, tools, unavailable:
  [[tool, reason]], undeclared, declared? (only when `not_started`),
  list_changed}]`. Under the `tool_calls` transport an MCP tool the model cannot
  see for its function name (invalid, or equal to another tool's) is listed in
  its server's `unavailable` with the reason `function_name_invalid` or
  `function_name_collision`, not in `tools`.
- `host_tools` is `[{name, command, network, allow_paths?, unavailable?}]`
  (`allow_paths` only when the declaration says `allow_paths = true`).
- `recovered` is always empty: `status` recovers nothing.
- `machine` is `{registry?, admission: {state: ready, not_yet_used?} | {state:
  unavailable, reason}, slots: {limit, taken}, runtimes: [{pid, data_dir,
  task_id?, state: running | waiting, holds?: slot | engine_gate,
  waiting_for?: admission | engine, behind?: [pid], limit?, since}],
  engine_gates: [{url, in_flight, limit, holders: [pid], waiting: [pid]}],
  stale_entries}`.

### The `task output` document

- `attempt` is the one shown; `attempts` lists every attempt the action has, each
  with its execution and the status its observation records. The text index
  lists the attempts only when the action has more than one; `attempts` always
  lists them.
- Each copy: `kind` is `result`, `stdout` or `stderr`; `source` is `blob`,
  `excerpt`, `full_payload` or `payload`; `bytes` is the size of the whole copy (a
  stream's text as UTF-8, a result as compact JSON) and `cut` says whether the
  model read a cut of it.
- `capture_cut` says whether the tool printed more than mimlys keeps, so that the
  whole copy is itself a cut of what it printed, and `captured_bytes`, present
  then, is how many bytes were kept. `copy_cut` says whether the stored copy is
  itself cut at its bound, which only a redaction that lengthens the text past
  three times the bound can do (a secret printed over and over), and is `false`
  for a copy that is whole.
- `bytes` and `source` are `null`, and `unavailable` (`no_streams`, `not_kept` or
  `removed`) says why, when the copy cannot be shown.
- With a flag, no terminal rule applies: the text is the string exactly.

### The `status --storage` document

- `filesystem.name` is `null` when the platform could not tell it.
- `tasks` is every task, the one that frees most first; `age_seconds` counts from
  `updated_at`.
- `unknown_records` is a count of the snapshot and promotion records that hold a
  word a newer release wrote; they are not in the sums. It is left out when 0.
- `demos_left` and `demos_kept` are each a list of `{path, bytes}` (the demos a
  stopped `mimlys demo` left, which the next demo removes, and the ones kept with
  `--keep`, which only you remove) and are left out when empty.

### The `task prune` document

- The plan alone is printed when nothing matched or the plan was not confirmed
  (no terminal and no `--yes`, or you answered no): `confirmed: false`, `deleted:
  []`, and none of the outcome keys (`freed_bytes`, `failed`, `untouched`, `left`,
  `no_task_removed`, `no_task_left`). `audit` is absent too when nothing was
  found at all.
- A run that went ahead has `confirmed: true` and all the outcome keys; `failed`
  is `null` when nothing failed, and `{task_id, error}` otherwise.
- `kept` is `promotion reversible`.
- `no_task` lists the directories of `workspaces` that no task refers to
  (`reason` is `no task: left by a refused creation`), `no_task_removed` those
  that were removed and `no_task_left` those with paths that could not be removed
  (the next `task prune` lists what remains; the exit code is 1). `total_bytes`
  and `freed_bytes` count them with the tasks.
- `left` names the deleted tasks that have files left, which the next start
  removes (a task listed there is also in `deleted`; its footprint is not counted
  in `freed_bytes`).
- When it did not finish, or `left` is not empty, the same object is printed and
  the exit code is 1. A stop signal ends it so: the tasks not reached are in
  `untouched`, and the error object has the kind `interrupted` and no
  `detail.request`.
- `newer_tasks` lists the tasks left alone for a word a newer release wrote.

### A request that took effect earlier, on a task deleted since

`grant`, `revoke`, `promote` and both forms of `rollback` can print, in place of
their row, `{applied: true, gone: true, request: <verb>, task_id}`. It is what a
repeated request finds when the request took effect earlier (a connection broke
after it was made) and its task has been deleted since: the grant, snapshot or
promotion it made went with the task. It is a success (exit code 0).

### The `rollback` and `promote` documents

- `rollback` prints the snapshot record `{snapshot_id, task_id, reason,
  manifest_hash, bytes, files, created_at, action_id, project_root}`, or the
  promotion record when reversing; `restored` is `false` on a failed promotion
  whose restore from the backup failed, until `rollback --promotion` restores the
  project.
- A reversal that is not confirmed prints `{plan, reversed: false}`; `plan` is
  `{promotion_id, entries, conflicts, edits_detected}`.
- `promote` prints `{plan, applied, promotion?}`; `plan` is `{task_id,
  base_snapshot, current_hash, changes: [{path, kind, bytes}], excluded,
  text_diffs}`. A conflict is the error `conflict` with `detail.paths`.
- `promote --patch` prints the plan alone, with no `plan` or `applied` around
  it.

### The `daemon stop` and `daemon restart` documents

- `daemon stop`: `pid` is the daemon that was asked, `also_stopped` (left out
  when empty) the processes of the daemons that took the store while it ended and
  were stopped too, and `paused` and `queued` hold the tasks of all of them.
  `stalled` (left out when empty) is `[{task_id, error}]`: the tasks no step ran,
  each with the failure of its step, which stay `running` for the next start to
  recover and are in neither `paused` nor `queued`.
- With no daemon: `{daemon: {running: false}}`, and `holder_pid` beside it (null
  when it cannot be read) when a command that runs embedded holds the store.
- When the store is still held after the wait: `{daemon: {pid, paused, queued,
  stalled?, also_stopped?, holder_pid}, error}`, exit code 1, with no `running`;
  `holder_pid` is null when it cannot be read, and `pid` is left out (with
  `paused` and `queued` empty) when no daemon answered the stop. `daemon
  restart` then gives the same with `restarted: false`.
- `daemon restart`: `stalled` (left out when the stop found none) is `[{task_id,
  error, state, halt_reason?}]`: each task the stop found stalled, with `error`,
  the failure the stop reported, and `state` and `halt_reason`, the task record's
  as read after the start (a recovery leaves it `halted` with `halt_reason:
  recovered` or `unknown_outcome`, or `running` again under
  `recovery.auto_resume`, which has no `halt_reason`). `stalled_again: {error}`
  beside `state` is for a task the start drove and whose step failed again
  (`{error}` is the shape of `task show --json`'s `stalled`; absent otherwise).
  An entry whose task could not be read after the start has no `state`, and the
  failure is said on standard error. A stalled task is in neither `resumed` nor
  `back_in_line`.

### The `toolchain revoke --all` document

- `removed` is `[{path, source: runtime | user, found_by: record | scan}]`.
- `per_task_entries?` is there on Windows only when there were per-task entries
  to remove: `{removed, failed: [{path, reason}]}`.
- `daemon?: {stopped: true, pid, paused, queued, stalled?, also_stopped?}` is there
  when a daemon ran it and stopped to do so (Windows; absent otherwise).
- On a partial failure the same object is printed and the exit code is 1. When
  the store is still held after that stop's wait, `daemon` is `{pid, paused,
  queued, stalled?, also_stopped?, holder_pid}` with no `stopped`, and the exit
  code is 1 (`unavailable`, component `daemon`, as for `daemon stop`).

### The `check` document

- `config_path` is null for the built-in defaults; `config.backends` is the table
  of backends.
- `default_backend` says whether a backend is named `default`.
- `deprecations` is an empty list, kept so that a reader of it is not broken
  (nothing is deprecated).
- `external_tools` is `[{tool, declared_by}]`; `undeclared_external_tools` the
  tools in the ceiling with no declaration; `short_shutdown_servers` is
  `[{server, shutdown_ms}]`; `host_tools` the names of the declared host tools;
  `host_tools_allow_paths` the names of the declarations with `allow_paths = true`.
- `xcrun_cache_missing?` (macOS) is the file that could not be made.

### What an error says

Every error is `{"error": {"kind", "message", "detail"}}` under `--json`, and
`error (<kind>): <message>` in text. The kinds are the eight of the "any error"
row, in one list that [the contract](../maintainers/contract.md) and the
[external design](../maintainers/external-design.md) keep too.

- **`invalid_request`** is a request that is not valid: a value outside its
  range, an id that is too short or matches several, a missing file. A
  configuration error carries `detail.parameter`, the key that failed. It is also a
  socket path past the system's limit (the remedy is yours: a shorter runtime
  directory).
- **`not_found`** names what does not exist: a task, an action, an attempt.
- **`state`**: the task's state does not allow the command. For a decision that
  names what is no longer pending (`approve` or `reject` with `--approval` or
  `--plan`, and every key at a card), it has `detail.state` (the task's state),
  `detail.pending` (what it waits for, as `task show --json` gives it, while it
  waits) and, when another request or plan waits now, `detail.approval_id` or
  `detail.plan_version`; nothing was decided.
- **`denied`** is what mimlys refuses on purpose, for safety, and a restart does
  not change:
  - a grant or an action beyond the policy or the ceiling, with no
    `detail.reason`;
  - a place on this machine that it cannot keep private (a data directory that
    another account owns, a link where mimlys's own directory must be, a registry
    directory or a socket that fails the daemon's own check): `detail.reason:
    "untrusted_place"` and `detail.path`;
  - a process of another account at the daemon's address (a daemon of another
    account, or a server that took the pipe's name): `detail.reason:
    "untrusted_peer"`, the message naming the account where the system gives it
    and **no `mimlys daemon restart`**, which cannot help;
  - the daemon's refusal of a request from its own tree (a tool run by a task) or
    from a client whose process id the system did not give: `detail.reason` is
    `own_tree` or `no_peer_pid` (the reason the daemon's `daemon.refused` event
    records).
- **`conflict`** has the keys of what it is with:
  - `detail.paths`: the files of a promotion or a rollback that you edited. A
    failed promotion carries `detail.kept` beside it, the paths left as they are
    because they were edited since; it is `conflict` for a refused plan, else
    `internal`.
  - `detail.holder_pid`: the process that holds the store.
  - `detail.with`: the id of another task that holds what was asked, as a string.
    It names the task that holds an overlapping scope (a halted source of a fork
    included), the task that holds the one place to run (LIM-X1), and the running
    task a `model probe` waits behind, in the daemon too. It is **absent** when
    the conflict is with the task's own step, cancel or request, and when it is
    with a process (`holder_pid`) or with files (`paths`); the message does not
    change.
- **`unavailable`** carries `detail.component`, which names what could not be
  reached; a script can match on the word:
  - `model_backend`: the model backend.
  - `tool_provider`: the tools' provider.
  - `permissions`: the permissions of a directory mimlys writes could not be
    applied (another runtime holds their lock, or it cannot be taken; Windows).
  - `download`: an interpreter download that failed, or one whose file is not
    the pinned build, with `url` and `last_status` beside it where there is one.
  - `daemon`: a daemon that this command cannot use, because it does not answer,
    the connection was lost and not made again, it refuses the request, or it runs
    another version, configuration or secret. The message names `mimlys daemon
    status` or `mimlys daemon restart`: what a restart or a wait can help. A
    daemon that went away under a request adds `detail.reason`: `not_sent` (none
    of the request left, so it did nothing; it can be run again) or `answer_lost`
    (it was sent and may have taken effect; the message names the command that
    shows whether it did, and it is never run again by itself).
- **`interrupted`** (exit code 1) is only what a stop signal says when it ends a
  command before its work was done: a second signal that leaves a request in
  flight, with `detail.request`, the id the request was sent under; or the first
  signal of `task prune`, which sends no deletion after it, with **no**
  `detail.request` (nothing was left in flight; its report is beside the error).
  The runtime and the daemon never answer with it.
- **`internal`** is a defect of mimlys, or a failure of this machine that it did
  not expect. Its message on the terminal ends with what to do, once (report it,
  with the output of `mimlys --version` and `mimlys status --json`), and
  `message` in `--json` does not repeat it.
- **What a daemon says of its own failure keeps its kind.** An error that the
  daemon answers a request with (`model probe`, `toolchain grant`, `revoke`) has
  the kind, the component and the detail keys the daemon gave, and a daemon that
  did not start (`daemon start`, or the start of `serve = "on_demand"`) has the
  kind its own process gave (`invalid_request` for a configuration it could not
  load, `denied` for a place it refuses), and `unavailable` with
  `detail.component: "daemon"` only when the process ended without saying one.
- **A command whose document is a report of its own** (`model probe`, `task
  prune`, `toolchain revoke --all`, `status` of a configuration that does not
  load, a `daemon stop` or `daemon restart` that found the store still held, or a
  `toolchain revoke --all` whose stop did) carries the same `error` object beside
  its report when it exits 1, so that a script reads the kind of every exit 1 in
  one place; no field of the report changes.

## Words a newer release wrote

A record that a newer mimlys wrote can hold a word this release does not know: an
event name, a state, a wait kind, a halt, failure or rejection reason, an action's
status or effect, a grant's kind. A command that reads shows the record as it was
written and marks the word; it never fails for it. Input from outside the store
(the configuration, the model's reply, a tool's result) keeps refusing a word it
does not know.

- **In text,** the word is followed by `(unknown to this release)`: `state
  quarantined (unknown to this release)` in `task show` and `task list`,
  `session.attached (unknown to this release)` and `reason=needs_review (unknown
  to this release)` in `events`, the metric's line in `metrics`, and the task in
  `status`. A record `task show` cannot read (an action whose status is new) is
  listed after the others, by its kind, its id and the word; the records that
  read are shown as always.
- **In `--json` there is one rule.** The field is as written, and the object that
  holds a word this release does not know has the key `unknown_to_this_release`: a
  list of `{field, word}`, `field` being the name of the field that holds the word
  (`event`, `state`, `wait_kind`, `reason.failure_reason`, `pending.pending`; for
  a list or a map, the field that holds it). A record with no such word never has
  the key. So:
  - in `events`, the key is in `record`;
  - in `task list`, in the row;
  - in `task show`, in `task` (the record as written) when the task's own record
    holds the word, and `unknown_records: [{kind, key, record}]` lists the other
    records of the task that hold one, each with the key in `record`;
  - in `metrics` and `status`, in the object itself, with `field` the group
    (`events_by_name`, `tasks_by_state`, `halts_by_reason`, `rejections_by_code`,
    `approvals_by_decision`, `actions_by_status`) or the field of the status
    (`pending`, `unknown_state`);
  - in `status --storage`, `unknown_records` is a count of the snapshot and
    promotion records that hold one;
  - in `task prune`, `newer_tasks: [{task_id, record, unknown_to_this_release}]`.

  In `status`, `pending` has the word as written for a task that waits for a kind
  this release does not know, and `unknown_state: [[task_id, word]]` lists the
  tasks in a state it does not know.
- **A command that would change or run the task refuses it,** with error kind
  `state`, naming the word and saying that the release of mimlys that wrote it is
  needed (see [Storage](./storage.md#going-back-to-an-older-release)).
