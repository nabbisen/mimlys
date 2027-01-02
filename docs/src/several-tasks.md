# Running several tasks

You can have several projects and several tasks. This page says how mimlys keeps them apart, what waits for what, and how a daemon changes it. It is written for the way you will meet it first: one terminal, then two.

## The short version

- **One store per user.** All your tasks live in one data directory, whichever project each works on. `mimlys task list` shows every one. Each task works on a private copy of its own project.
- **Without a daemon** (the default), a task runs inside the `mimlys` command that drives it, and that command holds the store for writing while it lives. From another terminal you can **read** (`status`, `task list`, `task show`, `events --follow`); a command that **writes** waits one second and then says that the store is in use, naming the process.
- **With a daemon** (`mimlys daemon start`, or `serve = "on_demand"`), one background process holds the store and runs every task of every terminal. You start a task in one, approve it from a second, close the first: the task goes on. A second task waits in a line that says what it waits behind. [Running mimlys as a daemon](./running-as-a-daemon.md) is the whole account.
- **Whichever you use,** all your runtimes together share the machine fairly: at most `admission_slots` executions at once (two by default), and one request at a time to your model engine (`max_in_flight`).

Look at your tasks, and at who runs and who waits, from any terminal. Both commands only read:

```sh,tested,both-shells
mimlys task list
mimlys status
```

## The details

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
  slot.
- **The registry.** The runtimes find each other through a small registry: a
  directory that holds a pair of small files for each slot taken, each engine gate held, each
  runtime that waits for either, and each daemon. It holds no task content, and nothing else on
  your machine that mimlys confines (a script, a module, a host tool) can write to it. A program you run yourself can, as it can write your files, and so can a tool server you declare, which is such a program ([What mimlys may do](./what-mimlys-may-do.md#tool-servers-run-with-your-rights)). Where it is is in the `run/` row
  of [Storage](./reference/storage.md).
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
  rules gets one request at a time.

  A second runtime's request waits for the
  gate (the task stays `running`; `task show` says `waiting for the engine
  at <url>: 1 of 1 (max_in_flight) in flight, held by runtime <pid>`,
  and `mimlys metrics` counts the wait as `engine_wait_ms`), and Ctrl-C once
  ends the wait with nothing sent, and so does the task's deadline (the task halts
  `budget_deadline`). `mimlys status` asks the engine without
  taking the gate, so it answers whatever is in flight. The request's own
  deadline starts when it is sent, not when it starts waiting.
- **If the registry cannot be used,** your work goes on. A runtime that cannot
  read or write the registry within two seconds runs as if it were alone, says
  so with a warning, records `task.admission_changed` with the state
  `unadmitted` and the reason in the task's events (for a lock that stays
  held: `the registry's lock is held by another operation (of this runtime or
  another)`), and `mimlys status` shows
  `admission: unavailable (<reason>); executions go on unadmitted` until the registry works
  again. When it works, `status` says `admission: ready (<taken> of <limit> slots taken)`, or, before
  any runtime of yours has taken a slot, `admission: not yet used (no runtime of yours has taken a
  slot)`.

  A runtime that ended without returning its slot (killed, or the machine lost
  power) leaves a stale entry; the next runtime that takes a slot removes it,
  and `mimlys runtime reap` shows and removes what a crash left.
- **Why a task waits.** A task whose execution cannot start waits for
  admission, as above. A runtime also runs at most one task at a time
  ([LIM-X1](./maintainers/limits-and-defaults.md)). Resuming a second is refused with
  `error (conflict): task <id> is running, and mimlys runs 1 at a time (LIM-X1): …`, naming the
  task that runs, and the task stays as it was. That is a refusal, not a wait, and a command
  drives one task, so you rarely meet it.

The examples on this page use the scripted model, so that they run anywhere; with a model of your
own the same commands apply. Make a folder with one file that has a spelling mistake, a script of
decisions that stands in for the model (one decision per step, the first a plan), and a
configuration of its own that points at both and keeps its tasks in that folder:

On Linux and macOS:

```sh,tested
mkdir -p mimlys-tryout/project
printf 'Hello, wrold!\n' > mimlys-tryout/project/greeting.txt
cat > mimlys-tryout/script.json <<'EOF'
[
  {"decision": "plan", "steps": ["read the file", "fix it"]},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "greeting.txt"}},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello, world!\n"}, "reason": "fix the spelling"},
  {"decision": "complete", "summary": "done"}
]
EOF
cat > mimlys-tryout/try.toml <<EOF
config_version = 2

[runtime]
data_dir = "$PWD/mimlys-tryout/data"

[backends.default]
kind = "fake"
script = "$PWD/mimlys-tryout/script.json"
EOF
config=mimlys-tryout/try.toml
```

On Windows:

```powershell,tested
New-Item -ItemType Directory -Force mimlys-tryout\project | Out-Null
[System.IO.File]::WriteAllText("$PWD\mimlys-tryout\project\greeting.txt", "Hello, wrold!`n")
@'
[
  {"decision": "plan", "steps": ["read the file", "fix it"]},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "greeting.txt"}},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello, world!\n"}, "reason": "fix the spelling"},
  {"decision": "complete", "summary": "done"}
]
'@ | Set-Content -Encoding ascii mimlys-tryout\script.json
@"
config_version = 2

[runtime]
data_dir = '$PWD\mimlys-tryout\data'

[backends.default]
kind = "fake"
script = '$PWD\mimlys-tryout\script.json'
"@ | Set-Content -Encoding ascii mimlys-tryout\try.toml
$config = 'mimlys-tryout\try.toml'
```

Run a task, find it (this folder holds one), then look at your tasks and at the task's events.
`events --follow` of a task that has ended prints its record and returns:

On Linux and macOS:

```sh,tested
mimlys --config "$config" run "fix the spelling in greeting.txt" --scope mimlys-tryout/project
task=$(mimlys --config "$config" --json task list | grep -o '"task_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
```

On Windows:

```powershell,tested
mimlys --config $config run "fix the spelling in greeting.txt" --scope mimlys-tryout\project
$task = @(mimlys --config $config --json task list | ConvertFrom-Json | ForEach-Object { $_ })[0].task_id
```

```sh,tested,both-shells
mimlys --config "$config" task list
mimlys --config "$config" status
mimlys --config "$config" events "$task" --follow
```

`mimlys runtime reap` removes what a crash left in the registry. In a world where no runtime
crashed, which is where these examples run, it says so, and that is what it should say:

```sh,tested,both-shells
mimlys --config "$config" runtime reap
```

## With a daemon: the line

A daemon runs one task at a time and puts the next ones in line.

- A task whose step failed (it is `running` in the store, and `task show` says it is stalled) is
  not one that runs, and holds no place.
- `mimlys task show <id>` of a task that waits says what it waits behind, and `mimlys status`
  lists the line.
- A client that closes does not stop its task. Ctrl-C in the client that follows it pauses the
  task at its next boundary.
- `mimlys daemon stop` pauses what runs, lists it, and resumes none: nothing resumes by itself.

[Running mimlys as a daemon](./running-as-a-daemon.md) is the whole account.

## Answering, pausing and stopping a task

From another terminal you can answer, pause or stop a task only when a daemon serves the store, or after the command that ran the task has ended. While a `run` without a daemon still drives the task, a second terminal can look at it but not act on it ("One job runs at a time", above).

From any terminal you can look at a task (`mimlys task show <id>`, `mimlys events <id>`,
`mimlys metrics`) and at the machine (`mimlys status`, which shows every backend with what its
probe found, the runtimes and what they wait for); the [command line](./reference/cli.md) lists
each command.

Without a terminal (a pipe, `--json`), a task that needs you stops with a message naming the
command to run: `mimlys approve <id>`, `mimlys reject <id>` or `mimlys answer <id> <text>`. The
command continues the task, in its own process or in the daemon when there is one.

Press Ctrl-C once to pause, twice to cancel. The step in flight starts no new action, and the
task pauses when what is in flight has finished; what can be undone is interrupted if the step is
still running 4 seconds after the signal.

An action that cannot be undone (an external write, a
host write, an external read that is not repeatable) is never interrupted by the first press: the
process says which one it waits for and why, and a second press interrupts it anyway. What such
an action did is then unknown, and so it is when it reaches its deadline or a limit, or its
connection is lost: the task halts with `unknown_outcome` and names the action, so that you can
check what it did before you resume. [Signals](./reference/cli.md#signals) has the whole account;
[How a task runs](./how-a-task-runs.md#what-persists-and-how-to-continue) says how to continue a
paused or halted task.
