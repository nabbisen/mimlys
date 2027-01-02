# Running mimlys as a daemon

mimlys runs in two ways, and you choose by whether a daemon is running.

- **Embedded**, the way it runs with no daemon. Each command is a runtime of its own. A command that
  runs a task owns the store while it lives, runs the task in its own process, and ends when the task
  ends or you stop it.
- **As a daemon.** One background process per user and data directory owns the store and runs the
  tasks of **every** command of yours. A command is then a client: it sends the daemon its
  request, follows the task if you asked it to, and ends. You can start a task in one terminal,
  approve it from a second one, and close the first.

A client that finds no daemon runs embedded. **Nothing changes until you start a daemon or ask for
one** (`serve = "on_demand"`, below).

## The two modes, side by side

| | Embedded | As a daemon |
|---|---|---|
| What it is | Each command is a runtime. | One process holds the store and runs every client's tasks; a command is a client. |
| How it starts | By running a command. | `mimlys daemon start`, or, with `serve = "on_demand"`, by the first command that finds none. |
| How it stops | When the command ends. | `mimlys daemon stop`; a stop signal; or by itself after `daemon_idle` (30 minutes by default) with nothing to do. |
| Closing the terminal | **Pauses the task** at its next boundary, as Ctrl-C does, and the command ends. | **The task goes on.** |
| Ctrl-C | Pauses the task at its next boundary. | Pauses it, in the client that follows it. |
| `--detach` | Refused: it needs a daemon. | The command returns when the task is running. |
| Your configuration and your secrets | Read by each command, so a change is the next command's. | **Read when the daemon starts.** |
| Two tasks at once | The second `running` task is refused (`conflict`). | The second waits in line, and says what it waits behind. |
| Another terminal | A second command that writes is refused while the first holds the store. | It approves, answers, cancels, follows. |
| Where its log goes | Standard error of the command. | `logs/daemon.log` under the data directory (10 MiB, five rotated copies). |

A daemon has **nothing to do** when no client is connected and no task is running, waiting for you,
recovering or in line. `daemon_idle` (`[runtime]`, from one minute to seven days, or `never`; see
[Configuration](./reference/configuration.md)) is how long it may have nothing to do before it ends.
A stop signal (SIGINT, SIGTERM or SIGHUP on Linux and macOS; Ctrl-C or the console's close on
Windows) sent to the daemon pauses what runs, as `daemon stop` does, and ends it; the signals of a
command are in [Signals](./reference/cli.md#signals).

`mimlys status` says which mode is in force, and, when a daemon serves, what `daemon status` says
first.

## Starting, stopping, restarting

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

Start the daemon, ask how it is, hand it a task with `--detach`, restart it and stop it:

```sh,tested,both-shells
mimlys --config "$config" daemon start                    # starts it, detached, and returns when it answers
mimlys --config "$config" daemon status                   # its process, version, uptime, clients, tasks
mimlys --config "$config" run "fix the spelling in greeting.txt" --detach --scope mimlys-tryout/project
mimlys --config "$config" daemon restart                  # stop, start, and resume what the stop paused
mimlys --config "$config" daemon stop                     # pause what runs, list it, end
```

The flags and the exit codes of these commands, and their `--json` output, are in
[Command line](./reference/cli.md). What each one does is here.

### `daemon start`

- **It returns once the daemon answers**, within two minutes. If it does not answer by then, the
  command says so, stops it and names its log.
- **The daemon is detached.** On Linux and macOS it leads a session of its own. On Windows it is a
  process with no console window and a process group of its own. Its standard streams are closed
  once it listens. `--foreground` keeps it attached, for a service manager or a test.
- **If a daemon already runs** for this data directory, the command says so and starts nothing.
- **The daemon holds the store's lock** and runs the tasks of every client of yours, one task at a
  time, in one line. A command that runs tasks finds it by its socket (on Linux and macOS) or its
  named pipe (on Windows), and sends its requests through it.

### `daemon stop`

`daemon stop` does three things, in this order.

1. **It pauses the running tasks at their next boundary.** A step that can be undone and is still
   running four seconds after the stop is interrupted and rolled back; its execution ends within two
   seconds of that. An action that cannot be undone, such as a call to an external tool that writes, is waited
   for until its own deadline: the command says which action of which task it waits for and until
   when at the latest, and says again when the wait is over.
2. **It lists** every task it paused and every task that waited in line, with the command that
   resumes each.
3. **It ends the daemon**, and says that the daemon stopped only when the store's lock is free
   again. A daemon that took the store meanwhile is stopped too, and named. The wait for the lock
   is two minutes at most, counted from the first daemon's answer. If a process still holds the
   store then, the command fails (`unavailable`, `detail.component: "daemon"`), names that process
   where it can be read, and lists what it paused.

**Nothing resumes by itself.** Three cases need a word more:

- **A task that waits in line with no step in flight** is at its boundary and is paused at once. The
  command lists it among the paused tasks, and `daemon restart` resumes it (see
  [below](#a-task-that-waits-in-line-with-no-step-in-flight)).
- **A stalled task** (its step failed, and nothing has handed the task over since) is `running` in
  the store, and no step will take a pause for it, so the command does not wait for one. It lists
  it apart from the paused ones, with the failure of its step and that the next start of the daemon
  recovers it. See [A stalled task](#a-stalled-task-holds-no-place).
- **A daemon that holds the store but does not answer yet** (one that is starting, or has not
  placed its socket) is waited for in the same way and stopped once it answers. If it never does,
  the command fails and names it.

**A command that runs embedded is no daemon.** If one holds the store, `daemon stop` says that no
daemon is running and names the command's process; it does not end it, and it ends in success.

### `daemon restart`

`daemon restart` is a stop, a start, and the resumption of exactly the tasks that the stop paused,
then the tasks that waited in line, put back in it in their order. Each is said by name (`task <id>
is back in line, behind task <id>`).

- **If the stop cannot finish** (the store stays held), the command fails and starts nothing.
- **With no daemon running** it only starts one.
- **A task the stop found stalled is not resumed.** After the start's line and before the
  resumptions, the restart says what the new daemon's start made of it: `task <id>, stalled before
  the restart, is now <state>`, in the words `task show` uses, read from the store and never
  assumed. Usually that is `halted: recovered after a restart; resume to continue`. It is
  `running` where `recovery.auto_resume` is set, and then the new daemon drives it (see
  [below](#a-task-a-start-recovered-is-driven-at-a-daemons-start)).
- **A task the start drove and whose step failed again** is said so, with the failure: `task <id>,
  stalled before the restart, is now running, and stalled again: no step runs it (<failure>); …`,
  as `task show` says it.
- **If the state cannot be read,** standard error says so and names `mimlys task show <id>`.

With `--json`, `stalled` lists each such task (`task_id`, `error`, `state`, `halt_reason?`,
`stalled_again?`), and is left out when none was stalled.

### `daemon status`

`daemon status` looks once and waits for nothing: the connection and each answer are bounded by
two seconds. It shows:

- the daemon's process, version, uptime and where it listens (a socket on Linux and macOS, a named
  pipe on Windows);
- the first twelve characters of the hash of its configuration, and whether your configuration file
  differs from the one the daemon read;
- its clients, counted as processes, with their connections beside them;
- the tasks it runs, those in line (`queued behind task <id>`) and those waiting for you;
- **each stalled task**, with the failure of its step and that the next start recovers it, in the
  words `daemon stop` uses. A stalled task is not one of the tasks the daemon runs: it is not in the
  list of running tasks, and it holds no place;
- its idle time (`idle exit: after <n> s with nothing to do`, or `never`) and the path of its log.

`--log` adds the tail of the log.

**A daemon that holds the store and does not answer** is named, with its process id, as starting or
ending, and the exit code is 0. `status` says the same.

### A stalled task holds no place

A daemon runs one task at a time, and counts the tasks a step runs. A task whose step failed is not
one of them, though the store says `running`. The next task in line starts, and a task you start or
resume later does not wait behind it. The stalled task stays as it is, with its failure, until the
daemon's next start recovers it. `task show` and `task list` say that it is stalled while a daemon
runs.

### A task a start recovered is driven, at a daemon's start

With `recovery.auto_resume = true` (see [Configuration](./reference/configuration.md)), a start
that recovers a task to `running` (a daemon that was killed while its step ran) drives it. In the
order the recovery found them, each takes the place or waits in line as a resumed task does, and
its step runs, with no command naming it. A task whose step fails stalls, as above, and the line
goes on.

**The option is a daemon's.** A command that runs by itself (embedded) recovers such a task
`halted: recovered after a restart; resume to continue`, whatever the option says, and you resume it
as any recovered task.

A task the start found `running` and left as it is (its record holds a word that a newer release
wrote) holds no place either: no step runs it, and the release that wrote the word acts on it.

### A task that waits in line with no step in flight

A task the start recovered and drives after another, or a task a decision sets running while another
task holds the place, is **at its boundary.** It is `running` in the store, no step runs it, and it
holds no place.

- `task pause` pauses it at once (`running` to `paused`) and takes it out of the line.
- `daemon stop` lists it among the paused tasks, and `daemon restart` resumes it.
- A cancel ends its wait as it ends any.

### A decision waits for the place

`approve`, `reject`, `answer`, and a `grant` or `revoke` that sets a task running, are recorded at
once. If another task holds the place, the decided task waits in line behind it, and the command
says so (`task <id>: queued behind task <id>, running since <time>`). Its step runs when the one ahead
leaves `running`. `daemon status` shows one task running and the other queued, never both running.
With the place free the task runs at once.

### A command that meets a daemon as it ends

A command that meets a daemon as it ends (its idle time, or a `stop`) before it has sent its request
runs as it would have with no daemon:

- under `manual`, it waits for the daemon to let the store go, saying so on standard error, and then
  runs embedded;
- under `on_demand`, it starts a new daemon.

The wait is two minutes at most: a daemon that still holds the store then is said as the error it
is. A daemon that ends answers the requests it had taken first.

### When a command fails beside a `daemon stop`

A command beside a `daemon stop` can still fail. It says whether it acted:

- **`not_sent`: nothing was done.** Under `on_demand`, a stop in progress also ends a daemon that
  the command has just started, so there is no daemon to send to. Run the command again.
- **`answer_lost`: it may have taken effect.** The request was sent and its answer never came. The
  message names the command that shows whether it did (`mimlys task list`, `mimlys task show
  <task>`). mimlys never runs it again by itself: look first.

Both are `unavailable` with `detail.component: "daemon"`, and `--json` carries the word in
`detail.reason`. A request is called not sent only when it is certain that none of it left.

One limit is known (on Windows): a command whose first connection meets a daemon in the instant it
closes can be told that what answered did not greet. It has sent nothing, and running it again
succeeds.

### Starting one without asking: `serve = "on_demand"`

```toml,fragment
[runtime]
serve = "on_demand"      # "manual" is the default
```

With `on_demand`, the first command that finds no daemon starts one (detached, with no terminal),
waits for it to answer, **says once, on standard error, that it started one, with its process id**,
and sends its request through it. The daemon outlives that command, and ends by itself after
`daemon_idle`. The next commands find it and say nothing.

- **Two commands at once** may each start one. The store's lock decides: the second daemon ends
  at once, naming the first, and its command goes through the first. Should the first one end
  before that, the command starts another.
- **A start that fails says why, and the command does not run embedded instead.** You asked for a
  daemon; mimlys does not give you another mode without telling you. The reason is the
  daemon's own (a configuration it cannot read, a store that something else holds, and so on).
- **The daemon is started with the environment of the command that started it**, so its secrets
  are that command's. See [what a daemon reads when it starts](#what-a-daemon-reads-when-it-starts).
- **Commands that only read never start one:** `status`, `status --storage`, `events`, `metrics`,
  `task list`, `task show`, `task output`, `toolchain list` and `promote --patch`. Nor do `check`,
  `runtime reap` and `daemon stop`.
- `toolchain grant` and `toolchain revoke` go through a daemon that runs (they are never refused
  because a daemon holds the store), and never start one: with none running they run embedded.
  On Windows, `toolchain revoke --all` stops the daemon first, because the permissions it runs its
  tasks under are what it removes; it says so before it asks, and waits for the store to be free
  as `daemon stop` does.

## What is different, plainly

### Closing the terminal

Embedded, closing the terminal ends the command, and the task pauses at its next boundary first, as
for Ctrl-C (`mimlys task resume` goes on with it). As a daemon, the task **goes on**: it belongs to
the daemon, not to the terminal that started it. Ctrl-C in a client that follows a task asks for a
pause at the next boundary, in both modes; closing the client leaves the task running.

The terminal's closing is a stop signal for an embedded command (the hangup, SIGHUP, on Linux and
macOS), with the first signal's rules: nothing new begins, an action that cannot be undone is
waited for, and the command ends in about five seconds, a step that can be undone being
interrupted and rolled back after four. What it writes after the terminal is gone is dropped.

On Windows the console's close is the same signal, but **Windows ends a process a few seconds after
its console is closed** (about five, as the signal's limit is), whatever it is doing. A step that
has not ended by then, an action that cannot be undone in particular, leaves the task `running`.
The next command recovers it as it recovers a task whose process died: `halted`, a reversible
action rolled back, an action that cannot be undone listed as of unknown outcome.

### `--detach`

`run`, `task new`, `task resume`, `approve`, `reject` and `answer` follow the task until it needs
you. **`--detach` returns as soon as the task is running** and leaves it to the daemon, so it needs
one: without a daemon it is refused, before anything is created. The line it prints says how to
follow the task, pause it or cancel it.

To pause such a task, give the scripted model slow steps first: this script has five decisions of
six seconds each, so the task is still running thirty seconds after it was started, and the pause
comes well within that. It works on a folder of its own, so
that it does not meet the task of the first example, which may still hold the project. (The daemon
reads the script when it starts, so the script is written before the daemon starts.)

On Linux and macOS:

```sh,tested
mkdir -p mimlys-tryout/slow
printf 'Hello, wrold!\n' > mimlys-tryout/slow/greeting.txt
cat > mimlys-tryout/script.json <<'EOF'
[
  {"raw": "{\"decision\":\"act\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"greeting.txt\"}}", "delay_ms": 6000},
  {"raw": "{\"decision\":\"act\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"greeting.txt\"}}", "delay_ms": 6000},
  {"raw": "{\"decision\":\"act\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"greeting.txt\"}}", "delay_ms": 6000},
  {"raw": "{\"decision\":\"act\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"greeting.txt\"}}", "delay_ms": 6000},
  {"raw": "{\"decision\":\"complete\",\"summary\":\"done\"}", "delay_ms": 6000}
]
EOF
mimlys --config "$config" daemon start
mimlys --config "$config" run "read the greeting" --scope mimlys-tryout/slow --detach
slow=$(mimlys --config "$config" --json task list | grep -o '"task_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
```

On Windows:

```powershell,tested
New-Item -ItemType Directory -Force mimlys-tryout\slow | Out-Null
[System.IO.File]::WriteAllText("$PWD\mimlys-tryout\slow\greeting.txt", "Hello, wrold!`n")
@'
[
  {"raw": "{\"decision\":\"act\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"greeting.txt\"}}", "delay_ms": 6000},
  {"raw": "{\"decision\":\"act\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"greeting.txt\"}}", "delay_ms": 6000},
  {"raw": "{\"decision\":\"act\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"greeting.txt\"}}", "delay_ms": 6000},
  {"raw": "{\"decision\":\"act\",\"tool\":\"read_file\",\"arguments\":{\"path\":\"greeting.txt\"}}", "delay_ms": 6000},
  {"raw": "{\"decision\":\"complete\",\"summary\":\"done\"}", "delay_ms": 6000}
]
'@ | Set-Content -Encoding ascii mimlys-tryout\script.json
mimlys --config $config daemon start
mimlys --config $config run "read the greeting" --scope mimlys-tryout\slow --detach
$slow = @(mimlys --config $config --json task list | ConvertFrom-Json | ForEach-Object { $_ })[0].task_id
```

`task pause` says that the step is in flight and that the request is taken when it has ended; the
task pauses at its next boundary. `daemon stop` then waits for that boundary and lists the task it
paused, with the command that resumes it:

```sh,tested,both-shells
mimlys --config "$config" task pause "$slow"
mimlys --config "$config" daemon stop
```

### What a daemon reads when it starts

A daemon reads your configuration file and the value of each secret (`env:NAME`) **once, when it
starts**. A command that finds a different file, or a different value for a secret, is refused
for what changes state, naming the key (never the value) and the remedy:

```sh,tested,both-shells
mimlys --config "$config" daemon restart
mimlys --config "$config" daemon stop
```

What only reads is not affected. After you edit the configuration, or change a secret in your
environment, restart the daemon. A version of mimlys that differs from the daemon's is refused
the same way; see [Upgrading](#upgrading).

**`mimlys status` tells you before a command is refused.** Its first line says `ready: no (the
daemon (pid 4242) that serves this data directory runs another configuration than this file, and
would refuse what changes state)`, and `next:` says to run `mimlys daemon restart`; with
`--json`, `ready` is `false` and `reason` is `daemon_differs`. A daemon that cannot be used for
this reason, or because it does not answer, is an error of the kind `unavailable` with
`detail.component` `daemon`, and its message names `mimlys daemon status` or
`mimlys daemon restart`.

## The line, and every reason a task waits

A task that waits says what it waits for, and, when it waits behind another, which. Each reason is
one row.

| What the task waits for | Where you see it | What it says |
|---|---|---|
| **Another of your tasks, in a daemon** (one task runs at a time in a runtime) | the command that follows it, `daemon status` | `queued behind task <id>, running since <time>`; it starts when that task leaves `running` |
| **Another task, embedded** | the command that tried | There is no line: a second `running` task is refused (`conflict`), naming the one that runs |
| **A slot, across your runtimes** (`admission_slots`, two by default) | `task show`, `status` | `waiting for a free slot: … of … (admission_slots) taken by runtimes …`; the task stays `running` |
| **The model server** (`max_in_flight`, one request at a time by default) | `task show`, `status` | `waiting for the engine at <url>: … of … (max_in_flight) in flight, held by runtimes …`; the task stays `running` |
| **The store, held by a daemon** | the command that tried | Refused: `the store is in use by the daemon (pid <pid>) since <time>: …`, and to run `mimlys daemon stop` first |
| **The store, held by an embedded runtime** | the command that tried | Refused: `the store is in use by runtime <pid> since <time>: …`, and to run it when that runtime has ended |
| **You** (an approval, an answer, a plan) | `task show`, `status` | `waiting for your approval`, `waiting for your answer` or `waiting for your approval of its plan`; it does not expire |

The slots and the model server's gate are explained in [Running several
tasks](./several-tasks.md).

**A wait in the line is recorded, so that a late start explains itself.** The task's events say
`task.line_changed` when it joins the line (`waiting`, with the task it waits behind), and again
when it leaves it: `started`, or `left` (a cancel, a pause or a delete took it out, the daemon
stopped, or its start was refused), each with how long it waited. `mimlys metrics` counts the
waits that ended (`line_wait_ms`, `line_waits`), for a task with `--task` and over all tasks, as it
counts the waits for a slot. How long the line is, and who is connected, are not metrics:
`mimlys daemon status` shows them.

**The line lives in the daemon, not in the store.** If a daemon ends in any way but `stop`, the
tasks that waited in line are left as they were (`created`, `paused` or `halted`; `status` lists a
`created` one as `not started`, with the command that starts each), and a task that waited to be
driven is recovered by the next command that writes. `daemon stop` lists them, and `daemon restart` puts them back in line.

### When the daemon ends after a defect

A daemon that meets a defect of mimlys's own ends **at once** (see [mimlys ended after a defect of its own](./when-something-goes-wrong.md#mimlys-ended-after-a-defect-of-its-own)), unless the defect is in one request, which ends that request alone and leaves the daemon going. When it ends:

- It removes its socket first (on Windows the pipe goes with the process), writes two lines to its log, and exits with 101 (see [Command line](./reference/cli.md)).
- A command that was talking to it, or following a task of it, ends with `unavailable` and `detail.component: "daemon"` (`answer_lost` when its request had been sent), and never waits for a daemon that is not there.
- A task that was running stays `running` in the store: `mimlys daemon start`, or any other command that writes, finds it and halts it `recovered` (or `unknown_outcome`, naming the action, when what was in flight could not be undone). The tasks that waited in line are left as they were, as when a daemon ends in any way but `stop`.

## Repeats

A request can reach the daemon and its answer be lost: the connection breaks. The command makes
the connection again and sends the same request once more, under the same request id, and answers
with **what the store recorded**. A request that was applied is applied once. Only when that
second sending gets no answer either, because the daemon is gone, does the command say that the
request may have taken effect (`answer_lost`, [above](#when-a-command-fails-beside-a-daemon-stop)).

Two commands are not sent again after a broken connection: `model probe` (a cut probe stopped and
removed what it made; ask again) and `toolchain revoke --all` (the daemon stops as it runs it). Each
says how to run it again.

One thing follows from that. A repeated creation finds its task as long as the task's record
stays, deleted or not. After `mimlys task delete --audit` nothing of the task is left, so a repeat
of the creation that comes after it makes **a new task**. A repeat comes right after a
reconnection, so you meet this only if you delete a task, with its audit, in that moment.

## Who may reach a daemon

- **Your own processes, and only yours.** The daemon's socket (on Linux and macOS, a file of mode
  0600 in a directory of mode 0700) or pipe (on Windows, which admits your account alone) is
  reachable by the user that started the daemon. Both ends check the other: the daemon refuses a
  process of another user, and a command refuses to send anything to a daemon that is not yours.
- **A process of another account at the daemon's address** is said (an error of the kind `denied`,
  `detail.reason` `untrusted_peer`, naming the account where the system gives it), and the command
  sends nothing. It does not tell you to restart the daemon: that is not your daemon, and nothing
  you start or stop changes who answers there.
- **Never the daemon's own tree.** The worker that runs a task, the tool servers it starts and
  what they start can ask the daemon nothing. A request from them is refused, with the reason
  (`own_tree`, or `no_peer_pid` for a client whose process id the system did not give; an error
  of the kind `denied`), and recorded (`daemon.refused`). This is what stops a tool from approving
  its own action.
- **What is not covered.** A process of yours outside the daemon's tree has your authority
  already, as it has over your files. A process that the daemon's tree starts and that leaves it
  (on Linux and macOS, one that begins a session of its own; on Windows, one that the tool server
  starts in the instant before the daemon marks the server) is not caught. This is the residual
  of the daemon's threat (THR-39 in the [threat register](./maintainers/threat-register.md)).

## Upgrading

A daemon runs the version of mimlys that started it, and **a client and a daemon of different
versions do not talk to each other**: the command says so, naming both versions. How to restart the
daemon after you install a new release, and what each release asks of you, is in
[Upgrading](./upgrading.md).

Where this is written: [Command line](./reference/cli.md), [Configuration](./reference/configuration.md),
[How a task runs](./how-a-task-runs.md).
