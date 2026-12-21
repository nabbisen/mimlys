# Command line

`mimlys` embeds the runtime: one process per command, your operating-system
user as the identity recorded on every decision. A command that writes locks
the data directory while it runs (a second one waits one second and then says
`the store is in use by runtime <pid> since <time>`, naming the process that
holds it; exit code 1, error kind `conflict`, `detail.holder_pid` in `--json`). The commands that only read (`status`,
`events`, `metrics`, `task list`, `task show`, `task output`, `toolchain list`,
`check` and `promote --patch`) do not take the lock: they open the store as a reader, so
they answer while another process runs a task, say so and never say "locked",
and they change nothing, not even a file: no recovery, no reaping of a leftover
worker, no migration, no `runtime.started` event. They show what is committed.
If the last runtime ended in the middle of a task, `status` says `recovery
pending: the next command that writes recovers it`; if another process holds
the store, `status` says `store: in use by runtime <pid> since <time>`. A store
written by a newer mimlys is refused with the reason; one from an older mimlys
says `migration pending`, and the next command that writes migrates it. Steps run only inside the process that drives the task,
so a command that leaves a task `running` follows it until the task waits,
pauses, halts or ends.

Global options: `--config FILE`, `--json`. Exit codes: 0 success, 1 runtime
or configuration error, 2 usage error.

| Command | What it does |
|---|---|
| `demo [--yes] [--keep]` | **From 0.15.** See mimlys work in a minute, with no model: one task from start to finish, in a store and a sample project of its own that it makes under `demo/` in your data directory and removes at the end. A script of decisions stands in for the model: it makes a plan, reads the one file of the sample (`greeting.txt`, with a spelling mistake), and proposes to write it fixed, which stops at the real approval card. Then the task completes, `promote --patch` shows the change, `promote` asks and writes it into the demo's own `project/`, and the file is read back. It reads nothing of your configuration but the data directory it names, never your own tasks, files or engine, and a daemon beside it neither serves nor sees it. **It asks twice** (the write and the promotion): with no terminal, or with `--json`, it needs `--yes`, which approves both and says `(approved by --yes)` each time; without either it is refused before anything is made (`invalid_request`). The lines that begin with a time are mimlys's own record of the task, as `mimlys run` prints them; one sentence before the first says so. Rejecting or halting at the card is a valid path: the demo's profile says `on_reject = "halt"`, so the card's `[r]eject` halts it (and the card says so), `[h]alt` halts it too, nothing is written and the demo ends there. A stop signal (Ctrl-C) at the card ends the demo as well: it says that the task was stopped, removes its directory and leaves your store as it was. `--keep` leaves the directory and prints the commands that look at it (`mimlys --config <dir>/config.toml task show <task>`); otherwise it is removed and said. A demo that was killed leaves its directory; the next demo removes it and says so, and `status --storage` lists it while it is there; a kept one is listed too, and only you remove it. The exit code is 0 when the demo ran to its end, whatever you chose, and when it was stopped at the card, as `mimlys run` ends when stopped there. **Example:** [here](../getting-started.md#4-the-demo) |
| `init [--engine llama-server\|ollama\|other] [--url URL] [--model NAME] [--yes]` | **From 0.15.** Write a first configuration for a model on this machine, at the path `check` reads (`--config FILE`, else `MIMLYS_CONFIG`, else the platform's). **A file that is there is never changed** (`invalid_request`, naming it; run `mimlys check`, or write another with `--config`). With a terminal and no flags it asks which engine (llama-server, Ollama, another OpenAI-compatible server on this machine, or none yet), whether to look for it (a look is one listing of models at that address and the engine's own read-only reports of its context, within LIM-M4; **a look sends no completion request**, which would load the model in Ollama: only the probe, after you agree to it, does), which model, whether to install the JavaScript interpreter (the question names the address and the hash the download is checked against) and whether to run the fitness probe of `model probe`. Without a terminal the flags answer: `--engine` and `--url` say where, `--model` names the model, and `--yes` agrees to look, to install and to probe; an engine that lists several models with no `--model` is refused, naming them. The address must be on this machine (`localhost`, `127.0.0.0/8` or `::1`): any other is refused with nothing written, and init never writes `locality = "remote"`, never downloads a model and never edits a file. The file is written whole (beside it, then moved into place; mode 0600 on Unix) and is commented for a person; "none yet" writes it with `[backends.default]` commented out, which `check` accepts. It says the engine's context when that is below what a task needs, how the probe came out (as `model probe` says it), and ends with the next step. **Example:** [here](../getting-started.md#5-your-model) |
| `run <goal> [--scope DIR] [--profile P] [--grant KIND:SCOPE]… [--steps N] [--deadline D] [--completion-check JSON] [--plan-first] [--effort LEVEL]` | Create and start a task, print events, prompt when it waits. `--effort quick\|standard\|deep` (from 0.13): the level, a budget and never a permission ([Effort levels](./configuration.md#effort-levels)); another name is a usage error (exit code 2). The first line printed says the level, who chose it, and what the task runs with: `effort    quick (you chose): steps 22, deadline 10m, backend default (qwen2.5-7b-instruct)`. Refused, and nothing is created, when the level has no key (`deep` until `[effort.deep]` is configured), is above `effort_max`, or runs on a backend that does not answer (the backend's name and the reason are said; from 0.13 this is so at every level, with or without `--effort`, where 0.12 created the task and halted it `backend_unavailable`). `--plan-first` (from 0.13): the model must plan before it acts or completes (it may ask you first), and you approve the plan before anything acts ([Plan first](../how-a-task-runs.md#plan-first-you-approve-the-plan-before-anything-acts)); the plan is printed, and at a terminal you are asked to approve, reject with a note, or cancel **Example:** [here](../getting-started.md#6-a-first-task) |
| `task new <goal> [--hold] [--plan-first] [--effort LEVEL] …` | Create (and start unless `--hold`). Without `--hold` a backend that does not answer refuses the creation, as on `run`, and nothing is created; `--hold` starts nothing and contacts no backend, so the task is created whether or not its backend answers. `--plan-first` and `--effort` as on `run` (the level line is printed first); a fork takes its source's level unless it is given `--effort`; a fork (`--from-task`) is plan-first only when it is given the flag itself **Example:** [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `task show <task> [--arguments]` | What the task cost (from 0.13): `effort` (the level, who chose it, its envelope), `cost` (the steps, both counts named: `7 steps decided; 6 of 22 counted against the budget`, where the steps **decided** are all the steps the model decided and the steps **counted** are the ones the budget and `steps` count, the step that ends a task (`complete`, `give_up`) not among them; after `resume --extend-steps`, the limit in force; the time against the deadline; the model time; the prompt, cached and completion tokens where the backend reported them), and `backends` (every backend and model the steps were decided with, with their steps, so that a task whose backend changed its model shows both). A line `context` says whose context budget the task has: `the level's value, N characters` or `the backend's (N characters)`; the backend's is read from the configuration at every step, so that lowering `context_chars` for an engine whose window is too small reaches a task already made, and the level's own value is bounded by it; `--json` has the same as `cost.context_chars` and `cost.context_source` (`level` or `backend`). A task recorded before 0.13 reads as `standard`, chosen by default, with the envelope of its own budgets. **From 0.15, a `running` task that a daemon has no step to run** (its step failed, and nothing has handed the task over since) **says so:** a line `stalled   no step runs this task: <the failure>; it stays `running`, and the next start of the daemon recovers it`, and `stalled: {error}` in `--json`. The store's state stays `running` and nothing is written for it; the command learns it by asking the daemon of this data directory, once, and says nothing of it when there is no daemon, one it cannot use, or an earlier one. And the task, its plan in force (its version, its steps and when it was made, for every task), grants and pending item; for a plan-first task, whether a plan is approved and which version (`gate      plan first; version 1 approved`), and, while it waits for its plan, how to decide. `--arguments` also prints every argument of the pending approval in full (sanitized), which the card may have cut **Example:** [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `task list` | Every task. **From 0.15, a task that a daemon has no step to run says so:** its row ends `[stalled: <the failure of its step>]` (the store says `running`; see `task show`) **Example:** [here](../several-tasks.md#the-short-version) |
| `task output <task> [<action>] [--attempt N] [--stdout \| --stderr \| --result]` | Show what an action produced, whole. The model reads a cut of a long result and of a long output; mimlys keeps the whole of each for you, and this shows it. Without a flag it says what the action has: its result, its standard output and its standard error, each with its size, whether the model read a cut of it, and the flag that shows the whole. A tool that printed more than mimlys keeps (a script's `output_bytes`, 1 MiB by default; a host tool's 4 MiB) has a whole copy that is itself a cut of what it printed, the first bytes: the index says so and says how many it kept; and a copy whose text a redaction made longer than mimlys stores (a secret printed over and over) is cut at its bound, and the index says that the stored copy is itself cut. With a flag it prints that copy alone, exactly as stored (the result as JSON), so that it can be piped; on a terminal a carriage return that ends no line is shown as `\r`, so that no text can hide what precedes it on its line, and the last line is ended. The action is the task's latest action that ran unless you name it (an id, or at least four characters of it); the copy is that of its latest execution unless you give `--attempt N`, and the index names the attempts the action has, each as it ended, when it has more than one, so that what an earlier attempt printed can be shown. It is a reader: it works while another mimlys process runs a task. Refused, with the reason: an action that is not the task's (`not_found`), an attempt the action does not have (`not_found`), one that never ran (`state`), an external tool's standard output or error, which it does not have (`state`), and a stream the model read a cut of whose whole copy is not there, because the action ran before 0.12 or `task delete` removed it (`not_found`). See [Storage](./storage.md) and [How a task runs](../how-a-task-runs.md#what-persists-and-how-to-continue) **Example:** [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `task resume <task> [--extend-steps N] [--extend-deadline D]` | Continue a created, paused or halted task. A task whose backend is now `remote` under a profile with `external = false` halts `policy` at once, naming both, and nothing is sent (the same at every command that sets a task running again) **Example:** [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `task pause <task>` | Pause when the step in flight has finished. **A task that waits in a daemon's line with no step in flight** (a recovered task, or one a decision set running behind another) **is paused at once** and leaves the line **Example:** [here](../running-as-a-daemon.md#--detach) |
| `task cancel <task>` | Cancel **Example:** [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `task prune [--state STATES] [--older-than D] [--audit] [--yes]` | List the finished tasks that match (`--state` takes `completed`, `failed`, `cancelled`; `--older-than` counts from the task's last change) with what each frees and the total, ask once, then delete each as `task delete` does; never a task that has not finished; a task whose promotion can still be reversed is listed as `kept: promotion reversible` and skipped; the audit stays unless `--audit`; on a failure it stops, names the failed task and the tasks it did not touch (exit 1); **from 0.16, at the first stop signal it sends no other deletion**: the deletion in flight finishes, the tasks not reached are `untouched`, and it exits 1 with the error kind `interrupted` (see "Signals"). A task whose deletion leaves files (`task <id> is deleted; N path(s) could not be removed and are left to the next start: …`) is deleted: the run goes on, lists its paths, and finishes with exit 1 and `left` in the report, so that a script sees that files remain. It also lists, in the same plan, each directory of the data directory's `workspaces` that no task refers to (a copy of a scope that a refused creation of an earlier release left) as `no task: left by a refused creation`, with its footprint, and removes it under the same confirmation; `--state`, `--older-than` and `--audit` do not apply to it, and it is removed before the tasks. A directory whose name is not a task's, and a link, are never listed or removed. Without a terminal and without `--yes` it deletes nothing **Example:** [here](./storage.md#reclaiming-space) |
| `task delete <task> [--audit] [--yes]` | Remove a terminal task's workspace, snapshots and outputs after showing what goes; the audit stays unless `--audit`. The files are listed in a journal before the rows go and every removal is attempted; one that fails is named by its path, the exit code is 1 and the message says that the task is deleted: `task <id> is deleted; N path(s) could not be removed and are left to the next start: …`, naming at most the first ten paths and counting the rest (`and N more`); the JSON error lists every path in `detail.paths`. A tree of any depth is removed, a directory a toolchain made read-only included; links are removed, never followed. The next command that writes finishes what is left **Example:** [here](./storage.md#reclaiming-space) |
| `task new <goal> --from-task T [--from-snapshot S]` | Fork: a new task from another task's snapshot, with its grants and history. A promotion's backup is not a source (it holds only the project's changed paths): `--from-snapshot` of one is refused (`invalid_request`). A part of the scope that cannot be read, or a name in it that is not valid UTF-8, refuses the creation (`invalid_request`), naming the path **Example:** [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `approve <task> [--note TEXT] [--approval ID \| --plan VERSION]` | Approve the pending action, which runs at once, or (from 0.13) the plan a plan-first task waits for, which ends the gate. `--note` (at most 500 characters, LIM-D2) is your own words for the model: it reads them as `approval_note`, beside the plan, or after the action's result. **From 0.16 a decision can name what it answers:** `--approval ID` is the approval request (the `approval_id` that `task show --json` gives as `pending_approval.approval_id`, or a prefix of four characters or more of any of the task's approval requests, as `revoke` takes a grant's: none matches, `not_found`; several, `invalid_request`, asking for more characters), and `--plan VERSION` is the plan; at most one of the two (together, exit code 2; `invalid_request` on the wire). **If what it names is no longer pending, nothing is decided:** error kind `state`, exit code 1, and no event is written. That is what happens when a grant from another terminal, or a revoke of a grant the action did not use, asked the request again under a new id, or when a rejected plan was replaced by the model's next, or when it names the other kind than the task waits for now (`--plan` for a task that waits for an approval, after the plan was approved elsewhere). Without a flag the command means what it always did: what is pending **Example:** [here](../how-a-task-runs.md#how-an-action-is-checked) |
| `reject <task> [--note TEXT] [--halt] [--approval ID \| --plan VERSION]` | Reject the pending action, or (from 0.13) the plan a plan-first task waits for; the task continues (a rejected plan keeps the gate: the model is asked for another, with your note as `rejection_note`) or halts. `--approval` and `--plan` (from 0.16) name what the rejection answers, and are refused, deciding nothing, when it is no longer pending, exactly as `approve`'s are **Example:** [here](../how-a-task-runs.md#how-an-action-is-checked) |
| `answer <task> <text>` | Answer the pending question. **Under a daemon, `approve`, `reject` and `answer` (and a `grant` or `revoke` that sets a task running) are recorded at once, and wait in line for the place when another task holds it** (from 0.15): the command says `task <id>: queued behind task <id>, running since <time>`, and `daemon status` shows the one running and the other queued **Example:** [here](../how-a-task-runs.md#what-your-goal-becomes) |
| `grant <task> tool NAME` · `host_tool NAME` · `network DOMAIN[:PORT]` | Issue a grant within the ceiling (`KIND:SCOPE` works too, as on `run --grant`); `host_read` and `host_write` are refused as reserved, and `tool run_host_tool` points at `host_tool` **Example:** [here](../how-a-task-runs.md#how-an-action-is-checked) |
| `revoke <task> <grant>` | Revoke a grant at once; `<grant>` is the grant's id or a prefix of four characters or more (fewer is `invalid_request`, as for `--approval`) **Example:** [here](../how-a-task-runs.md#how-an-action-is-checked) |
| `events [<task>] [--since N] [--follow]` | Events in order; `--follow` of a task another process runs polls the store every half second (it takes no lock) and ends when the task ends. A task that is `running` while no runtime holds the store is waited for five seconds (the follower says so); if none takes the store in that time it says `recovery pending` and ends **Example:** [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `metrics [--task T]` | Derived counts, from the events and the records: **by effort level** (`by_effort.<level>.…`: the tasks by state, the steps, the model time and the prompt, cached and completion tokens; for `--task`, the task's own level), tasks by state, events by name, rejections by code, denials by reason and by grant kind, halts by reason, approvals by decision, the decisions about a plan-first task's plan (`plan_approvals_by_decision`, there only when there is one; a rejection `plan_required` is counted in `rejections_by_code` under `state`, its reason in the event), actions by status, the waits (`admission_wait_ms` and `admission_waits`: the executions that waited for a slot among your runtimes; from 0.14, `line_wait_ms` and `line_waits`: the tasks that waited in a daemon's line, each wait counted when it ends, by the task's start or by its leaving the line; `engine_wait_ms` and `engine_waits`: the model requests that waited for the engine's gate; for a task with `--task`, over all tasks without), and the context and model measures. A rising rejection rate is a defect of the interface the model is given (its tool definitions, the instructions, the transport): investigate it, do not tolerate it as noise **Example:** [here](../how-a-task-runs.md#what-persists-and-how-to-continue) |
| `runtime reap` | Removes the registry's stale entries and lists them (a runtime of yours that ended without returning its slot or its engine gate, or a file there that cannot be used); every runtime that takes a slot does the same first. It opens no store, works while other runtimes run, and creates nothing when there is no registry yet. The registry is the small directory under your runtime directory where your runtimes find each other (see [Running several tasks](../several-tasks.md#the-details)) **Example:** [here](../several-tasks.md#the-details) |
| `status --storage` | The store's path, its filesystem and whether it can reflink, the bytes by kind (working trees, snapshot objects exclusive and shared, blobs, interpreters, database and WAL, temporary) and the tasks that hold the most (ten in text, all in JSON) with state, age and what deleting each frees. **From 0.15** it also lists, each with its path and size, the demos a stopped `mimlys demo` left (the next demo removes them) and the demos kept with `--keep` (nothing but you removes them). Read-only; see [Storage](./storage.md) **Example:** [here](./storage.md#seeing-what-is-stored) |
| `status` | **Opens with whether a task can run now** (from 0.15): `ready: yes`, or `ready: no (<why>)`, then `next: <one step>`. The reason is the first of six that holds, in this order: the configuration does not load (`configuration_invalid`; the error follows, exit code 1), the default backend cannot decide (`no_backend`: no model is configured, or a fake backend has no script; `next` says to run `mimlys init`, which writes a configuration for your model, when there is no configuration file, and the file's path and the book's page when there is one, since init never edits a file), it does not answer within LIM-M4 (`backend_unavailable`, naming its URL), it answers and does not list the configured model (`model_not_listed`, naming those it lists), a daemon serves this data directory and would refuse what this command changes because it runs another version, another configuration file or another value of a secret (`daemon_differs`, naming the daemon's process; the step is `mimlys daemon restart`; what only reads is served all the same), or another runtime of yours holds the store (`store_in_use`, naming its process; the daemon that serves you holds it by design and is no reason, and one that does not answer yet or any more is `store_in_use` too, with its mode line naming it as starting or ending). Then: the store (free, in use by another runtime and which, recovery pending, or not created yet), version, data directory, **every configured backend, probed at once within one limit (LIM-M4, five seconds, however many there are)**, one line each, the one named `default` first: `backend         <name>: <kind> <model> (<locality>); reachable, model listed; resident yes \| no \| unknown; decision transport …; context …; last probe: <class>, measured on this machine on <date>` (or `last probe: not probed`; `unreadable (…)` when the record cannot be read; a result measured with another model than the backend names now says so). `resident` is whether the engine holds the model in memory: Ollama's word, from `/api/ps`; always `yes` for a llama-server, which holds the one model it was started with (it says the process holds the model, not that its pages are still in memory: after other programs' use of memory the first request may wait for the disk); `unknown` for another engine and for one that is not reachable. The last probe is read from `probe-results.json` in the data directory, which `mimlys model probe` writes. A backend that cannot be used as configured (a `schema` mode its server refuses, a `fake` script that cannot be read) has one line that says `cannot be used: <reason>` where the findings would be, and the others are shown as ever; the exit code stays 0. A line is, for each backend, (kind, model, locality, reachable, decision transport with the engine's reason when `auto` chose the envelope, structured-output mode of the envelope transport, and the engine's context: `context: <n> tokens per request (needs about <m>)`, or `context: unknown (needs about <m>)` where the engine reports none, worded `context: unknown (Ollama sets it when it loads the model; needs about <m>)` for an Ollama that has not loaded the model; below the need, one `warning:` line says what to set (with several backends it names the backend: ``warning: backend `small`: …``), `num_ctx` in an Ollama Modelfile or `-c` for llama-server (the whole `-c` when it has several slots, or `--parallel 1`), and the command goes on with exit code 0; `run` and the other commands that start a task print the same line once on standard error, for the backend that runs the task only, and contact no other, and for an Ollama whose context the probe could not read, again after the first reply from the model, when it is loaded, if it is too small), tier, each clause by letter and word with its state and primitive (and, beside them, `clause C cpu`: the CPU part of clause C, which is never part of the tier; see [Host tools](./host-tools.md#the-cpu-share)), declared host tools, configured servers with their tools (with no data directory yet no server is started: `servers: not started (no data directory yet)`, and the tools each declares are listed as declared), running and pending tasks, and the machine view: `admission: ready (<taken> of <limit> slots taken)`, `admission: not yet used (no runtime of yours has taken a slot)` (the registry's directory is not there yet; it counts as ready, and `status` makes nothing in the registry: a read command only reads) or `admission: unavailable (<reason>)` (the registry's directory cannot be used, judged from its metadata, so executions go on unadmitted; the first slot taken decides for real), then a line for each runtime of yours that is running (it holds a slot or an engine gate) or waiting (`waiting for a free slot: 2 of 2 (admission_slots) taken by runtimes <pids>`), with its pid, since when, its task and data directory, an `engine gate <url>: 1 of 1 in flight (runtime <pid>); waiting: runtime <pid>` line for each endpoint whose gate is held or waited for, and `registry: n stale entries` where a crash left some (see [Running several tasks](../several-tasks.md#the-details)). Beside the backends, **the three effort levels** (from 0.13), one line each: `effort    quick     backend default (qwen2.5-7b-instruct); steps 22, deadline 10m`, its backend and the keys it sets; `not configured: …` for a level that would be refused for want of a key (`deep`, until `[effort.deep]` is configured); `refused for the default profile` for a level that `effort_max` forbids ([Effort levels](./configuration.md#effort-levels)) **Example:** [here](../several-tasks.md#the-short-version) |
| `model probe [<backend>]` | The fitness probe (REQ-MDL-011): one small scripted task against the real model, to learn whether it **acts** on this machine; see [Is this model appropriate?](./configuration.md#is-this-model-appropriate-mimlys-model-probe). mimlys makes a scope of its own under the data directory (`tmp/probe-<id>/`) with one file, asks for one edit (*Change the word red to blue in the file probe.txt.*) with `read_file`, `write_file` and `replace_in_file` and no other tool, at most 8 steps and 120 seconds (LIM-E2, LIM-E3), and **reads the file itself** when the model says it is done: the model's word is never the verdict. The class is `acts`, `incomplete` (it proposed an action, accepted or rejected, but did not get there), `plans_only` (it never proposed one) or `no_structured_call`; the first two carry how the probe ended, the detail `not_finished`, `not_verified` (it said it was done and the file was not as asked), `asked_user` or `gave_up`. An engine that cannot be reached is said (`unreachable`) and **not recorded**, and the command exits 1, so that the last measurement of the backend stays. The result is printed with the steps, the model time per step, the transport, the model and the date, and recorded in `probe-results.json` in the data directory (one entry per backend, the latest; written whole and atomically, owner-only). While a daemon holds the store (from 0.14), the probe is a request that the daemon runs, on the store it holds, and the answer is the same; Ctrl-C reaches it, and a task that is running in the daemon makes it refuse, `conflict`, naming that task (one task runs at a time). The command exits 0 whatever the class (a class is a measurement); it exits 1 when it could not measure (an engine that did not answer, an unknown backend, a remote one without its permission, the store in use, a record it cannot read, `not measured` because another runtime kept the engine's gate for the whole time). Without a name, every local backend is probed, `default` first, one after the other, and each remote one is left out with a line that says so and how to probe it (`mimlys model probe <name>`); a remote backend is probed only when named, with `policy.remote_backend_allowed`, after a line that says it sends a fixed mini-task and nothing of yours. The probe's task, its workspace and its scope are deleted when it ends, whatever the class; it writes no event into the history of your tasks; a probe a crash cut short is removed by the next command that writes. It **writes**, so while another process holds the store it is refused, naming that process (`the store is in use by runtime <pid> since <time>`; exit 1, error kind `conflict`). Its requests take the engine's gate like a task's, and its tools take no admission slot. Ctrl-C (or SIGTERM) ends the probe within LIM-O1: the request in flight, or the wait for the gate, is cancelled, what the probe made is deleted, **no class is recorded** for the backend it was on (the other backends already measured keep theirs; the rest are not probed), one line on standard error says so, and the exit is 0 **Example:** [here](./configuration.md#is-this-model-appropriate-mimlys-model-probe) |
| `toolchain list` | The read set host tools run under and each declared tool's paths; on Windows whether each carries the container's permission, and one line, `per-task entries on N task(s)`, for the permissions each task's workspace carries **Example:** [here](./host-tools.md#what-toolchain-list-shows) |
| `toolchain grant <path> [--yes]` | Windows: add, after asking, the worker container's read permission on a toolchain directory, recorded for exact reversal (a read path that is the data directory, inside it or above it is refused); elsewhere nothing is needed and the command says so. **With a daemon running (from 0.14) they are requests the daemon runs**, never refused for the store's lock: the daemon's process, which is yours, writes the permission and the record, and the tasks that start after it see it; with none running they run embedded and start none, even under `serve = "on_demand"` **Example:** [here](./host-tools.md#windows) |
| `toolchain revoke <path> [--yes]` | Windows: remove, after asking, the permission that `toolchain grant` recorded (a directory that holds no entry is left untouched, and the command says so: `applied: false` with `reason: no_entry` in `--json`); elsewhere nothing is needed and the command says so. **With a daemon running (from 0.14) they are requests the daemon runs**, never refused for the store's lock: the daemon's process, which is yours, writes the permission and the record, and the tasks that start after it see it; with none running they run embedded and start none, even under `serve = "on_demand"` **Example:** [here](./host-tools.md#windows) |
| `toolchain revoke --all [--yes]` | Windows, before an uninstall: remove every permission the container holds (mimlys's own directories and the declared read paths included, found by a bounded scan if the record lost them), remove the per-task entries of every task (found on disk) and delete the container profile and the record; elsewhere nothing was changed outside the data directory and the command says so. A path with `--all` is a usage error (exit 2). **With a daemon running (Windows) the daemon stops first, as `daemon stop` does** (the plan says so before it asks), because the permissions it runs its tasks under are what the command removes; it ends after the answer, and `mimlys daemon start` starts it again and applies mimlys's own entries again. **From 0.15 the command then waits for the store as `daemon stop` does:** a daemon that took the store meanwhile is stopped too, and a store still held when the wait ends fails the command as it fails `daemon stop`, with the permissions it removed reported all the same **Example:** [here](./host-tools.md#windows) |
| `daemon start [--foreground]` | **From 0.14, on Linux, macOS and Windows.** Start the daemon of this data directory: it detaches (a session of its own on Linux and macOS, a process with no console window and a process group of its own on Windows; its standard streams closed once it listens) and returns when it answers; `--foreground` keeps it attached, for a service manager. The daemon holds the store's lock and runs the tasks of every client of yours in one line; a command that runs tasks finds it by its socket (on Windows, its named pipe) and sends its requests through it, and without a daemon it runs embedded, as before. It exits by itself after `[runtime] daemon_idle` with no client and no task running, queued or waiting for you. With `[runtime] serve = "on_demand"` (the default is `manual`) the first command that finds no daemon starts one, says so once with its pid, and goes through it; a start that fails is said and the command does not run embedded. **From 0.15 a command that meets a daemon as it ends** (its idle time, or a stop) **before it has sent its request runs as with no daemon:** it waits for the store, two minutes at most, saying so on standard error, then runs embedded; with `on_demand` it starts a new daemon. **A command beside a `daemon stop` can still fail, and says whether it acted:** `detail.reason` is `not_sent` (nothing was done; run it again) or `answer_lost` (it may have taken effect; the message names what shows it, and it is never run again by itself). The book's page [Running mimlys as a daemon](../running-as-a-daemon.md) sets the two modes side by side. Its log is `logs/daemon.log` under the data directory (10 MiB, five rotated copies). **Example:** [here](../running-as-a-daemon.md#starting-stopping-restarting) |
| `daemon stop` | Pause the running tasks at their next boundary (an execution within two seconds; an action that cannot be undone is waited for to its own deadline, and while it waits the command says which action of which task it waits for and until when at the latest, and says again when the wait is over), list each task it paused and each task that waited in line, with how to resume it (**a task that waited in line with no step in flight, from 0.15, is paused at once and is listed among the paused**), **and (from 0.15) each task it could not pause because no step ran it** (its step failed, and nothing has handed the task over since: it is `running` in the store, and the command does not wait for a pause that no step will take), apart from the paused ones, with its id, the failure of its step and that the next start recovers it, and end the daemon. **Nothing resumes by itself.** **From 0.15 it says that the daemon stopped only when the store's lock is free:** a daemon that took the store meanwhile is stopped too, and named; if the store is still held two minutes after the first daemon answered the stop (one wait, not one for each daemon), the command fails (`unavailable`, component `daemon`), names the process that holds it where that can be read, and lists what was paused. **With no daemon answering while a daemon holds the store** (one that is starting, or has not placed its socket) it waits the same way, stops that daemon if it comes to answer, and fails the same way if it does not; a store held by a command that runs embedded is no daemon's: the command says that no daemon is running, names the command's process, and ends in success. **Example:** [here](../running-as-a-daemon.md#starting-stopping-restarting) |
| `daemon restart` | A stop (as above: if the store stays held, the command fails and starts nothing), a start, and the resumption of exactly the tasks the stop paused, said by name; then the tasks that waited in line put back in it, in their order, each said by name (`task <id> is back in line, behind task <id>`). **A task the stop found stalled is then said with what the start made of it** (from 0.15), after the start's line and before the resumptions: `task <id>, stalled before the restart, is now <state>`, with the state read from the store after the start, in the words `task show` uses (`halted: recovered after a restart; resume to continue`, or `running` under `recovery.auto_resume`); **a task the start drove and whose step failed again says so,** read as `task show` reads it (the record, and the daemon's own list of the tasks no step runs): `task <id>, stalled before the restart, is now running, and stalled again: no step runs it (<failure>); it stays `running`, and the next start recovers it`, never merely `running`; it is not resumed by the restart, and a state that cannot be read is said on standard error, naming `mimlys task show <id>`. A daemon that ended any other way leaves its queued tasks `created`, and `status` lists them (`not started`). **Example:** [here](../running-as-a-daemon.md#starting-stopping-restarting) |
| `daemon status [--log [LINES]]` | The daemon's process, version, uptime, socket and configuration hash (and whether this file differs from it), its clients (counted as client processes, by their pid, with the connections they hold beside them), the tasks it holds (running, queued behind which task, waiting for you), **and, from 0.15, each stalled task** (a `running` task that no step runs, because its step failed) **with its failure and that the next start recovers it, in the words `daemon stop` uses** (`--json`: `daemon.stalled: [{task_id, error}]`, absent when none), and, with `--log`, the last lines of its log. **From 0.15 it looks once and waits for nothing** (the connection and each answer are bounded by two seconds): a daemon that holds the store and does not answer is named as starting or ending, with its pid (`--json`: `daemon: {running: true, answers: false, state: "starting_or_ending", pid, log, log_tail}`), and the exit code is 0. `status` names it the same way. **Example:** [here](../running-as-a-daemon.md#starting-stopping-restarting) |
| `check` | Validate the configuration and print it, in the form of `config_version = 2`; a version-1 file gets one line saying that its form is deprecated (read through 0.14); a file with no backend named `default` gets one line saying so; an empty `[backends]` header in a version-1 file is refused like any `[backends]` entry **Example:** [here](../when-something-goes-wrong.md#when-something-goes-wrong) |
| `interpreters list` | The configured interpreters and whether they are installed **Example:** [here](../install.md#the-other-way-build-it) |
| `interpreters install <language> [--from FILE]` | Verify by hash and install an interpreter build (download of the shipped build without `--from`, within two minutes and retried three times on a transient failure; if it still fails, the error is `unavailable`, component `download`, and `--from FILE` is the remedy) **Example:** [here](../install.md#the-other-way-build-it) |
| `rollback <task> [--snapshot S]` | Restore the workspace to a snapshot (the latest by default). A promotion's backup is not a target: it holds only the project's changed paths, so `--snapshot` of one is refused (`invalid_request`) and names `rollback --promotion` **Example:** [here](../getting-started.md#7-bringing-it-in) |
| `rollback <task> --promotion P [--yes] [--overwrite-edited]` | Reverse a promotion from its backup: it lists the paths it will restore and asks; **without a terminal it needs `--yes`** (a script must pass it), otherwise it changes nothing and says so. A path edited since the promotion refuses the reversal unless `--overwrite-edited`. It takes an `applied` promotion, and a `failed` one whose own restore from the backup failed (the message of that failure names this command); once, never twice **Example:** [here](../getting-started.md#7-bringing-it-in) |
| `promote <task> [--yes] [--summary] [--patch]` | Diff against the base, refuse conflicts, back up, ask, write; `--patch` prints a patch and writes nothing **Example:** [here](../getting-started.md#7-bringing-it-in) |

**`--detach`** (on `run`, `task new`, `task resume`, `approve`, `reject` and `answer`, from 0.14) returns when the task is running, and leaves it to the daemon: the line it prints says how to follow, pause or cancel it. It needs a daemon: without one it is refused, saying so, before anything is created. `status` says which mode is in force (`mode: embedded`, or served by the daemon, with its process and socket).

A `<task>` is an id or a unique prefix of at least four characters.
Durations are `30s`, `15m`, `2h`, `1d`.

## The approval prompt

The prompt is rendered by the runtime from the canonical action, never by
the model or a tool. Every external string is quoted; invisible characters
are removed with a notice; the model's `reason` is shown separately and
marked untrusted.

- `a` approves. The action runs under the grants in force at that moment. A key at the card
  (`a`, `r`, `h`) answers **the request the card showed**, and no other (from 0.16): if the
  request was asked again while you read it, or decided from another place, the key decides
  nothing. When a card waits for the same action again, the prompt says one line (`the request
  was asked again: here it is as it stands now`; for a plan, `the plan was replaced: here is the
  new one`) and shows it. Otherwise (the other place decided it, or the card that waits is
  another action's) it says one line first, `your key decided nothing: that request is no longer
  pending` (for a plan, `…: that plan is no longer pending`), and shows the card that waits or
  follows the task. It never says who decided.
- `r` rejects with an optional note the model sees as user text.
- `h` rejects and halts the task.
- `g` issues a grant. The pending request is withdrawn and shown again under
  the new grant set, because an approval binds to one action and one grant
  set. A grant is not a decision, and names nothing.
- `v` prints every argument in full, sanitized, and asks again;
  `mimlys task show <task> --arguments` prints the same from another terminal.

The card names every argument, the declared destinations and the paths first,
then the others, the shortest value first. Each value has its own share of the
card after the fixed lines and the model's reason, and a value that is cut says
how many characters are missing: `… (120 more characters)`. An argument name
that is not a plain identifier is shown quoted and sanitized. An action whose
argument names cannot all be named within the card's bound is refused before it
is recorded (`denied`, reason `arguments_do_not_fit`).

An approval of a host tool carries one more line, `Tier`, with the tier
in force and any best-effort clause the administrator accepted, so the
confinement the tool runs under is on the screen with the command.

Without a terminal the prompt is not shown: the command prints the pending
item and exits 0; `approve`, `reject` and `answer` continue the task from
another invocation.

## The plan prompt

`run --plan-first` (and any command that follows a plan-first task) shows the plan the task
waits for in the same fixed template, with the step each on a line of its own, quoted and
sanitized, and reads one of:

- `a` approves; `n` approves with a note, which it asks for (at most 500 characters).
- `r` rejects and asks for another plan, with an optional note the model reads as `rejection_note`.
- `h` rejects and halts the task `approval_rejected`.
- `c` cancels the task.

Without a terminal the command prints the plan and says how to decide
(`mimlys approve <task> [--note TEXT]`, or `mimlys reject <task> --note TEXT`), and exits 0. A
stop signal at the prompt leaves the task waiting, as at an approval, with a line that says so.

## When the reader of the output goes

A pipe whose reader has gone (`mimlys events <task> | head -1`) is not an
error of the command (REQ-CLI-009). The command stops writing, says nothing
about it, and ends with the exit code its own work earned: 0 for a reader of
the store (`events`, `status`, `task show`, `task list`, `metrics`, …), 1 for
one that failed, as without the pipe. It never panics and never prints a
"broken pipe" line on standard error.

- **A command that does work does it all.** `mimlys run … | head -1` goes on
  to the end of its task, with its output dropped, and ends with the code the
  task earned: a closed pipe is not a stop signal, and it never leaves a task
  half run. To stop a task, stop it (see Signals).
- **`events <task> --follow` ends.** On Linux it asks its standard output
  between its polls, so that it ends within half a second of the reader going,
  also when the task has nothing more to say, and also with `--json`, which
  writes nothing until the end. On macOS and Windows it learns that the reader
  has gone from a write that fails, so that a follower with nothing to write
  goes on until the task ends or it has a line to write.
- **Any other failure to write** (a full disk, an I/O error) is not a reader
  that has gone: it is said once on standard error (`error (internal):
  cannot write to standard output: …`), the rest of the output is dropped, and
  the exit code is 1 even when the work succeeded.

Lines on standard error stay there, and the same rule holds for them: a
command whose standard error has been closed (`mimlys … 2>&1 | head -1`, or a
pipe whose reader has gone) does not panic. A line it cannot write (an error
line, a warning, a note) is dropped, nothing else is said of it, and the
command ends with the exit code its work earned: 1 for a command that failed,
0 for one that succeeded and only had a warning to say. A closed standard
error is never a reason for a different code.

## Signals

At an approval or question prompt, a stop signal ends the wait: `mimlys run`
exits 0 within LIM-O1, the task stays `waiting_user`, and one line on standard
error says what to do next:

```text
stop signal: <task> is still waiting for your approval; decide later with mimlys approve <task> or mimlys reject <task>
```

(For a question it names `mimlys answer`.) A decision typed at the moment of the
signal is not applied. The usual state line of the command is printed on
standard output.

Ctrl-C (and SIGTERM on Unix) once asks for a pause. Three things follow at once:

- The step in flight **starts no new action.** If its model request returns
  and proposes an action, the action is closed `cancelled` without starting
  (nothing ran, so the record is exact), its observation says that your stop
  signal came before it began, and the task pauses. This holds for every action,
  also for one that needs no approval.
  The check and the start are safe against a signal: the step looks at the
  request, records the action as running, and looks again before the call. An
  action is either not begun (a signal that came before the record is seen by
  the second look, and the action is closed without a call) or it is recorded as
  running when the process looks at what is in flight, and the process then
  waits for it or interrupts it by its kind, as described below. The signal
  itself never waits.
  A wait made before anything is sent (the check of an external tool's
  definition just before its call, and the wait for its server to be started
  again if it died since that check) ends at this first signal too: the action
  is closed as not begun, `cancelled` with the same observation, whatever the
  tool does. Nothing was sent, so nothing is unknown, and the task pauses (it
  never halts as `tool_unavailable`).
- **No new step begins.** A step that would begin after the signal ends at once,
  without a model request, and the task pauses.
- The task pauses when what is in flight has finished.

The first signal says which pause it is (from 0.16). With a step in flight:

```text
stop signal: the task pauses when the step in flight has finished (press Ctrl-C again to cancel it)
```

With no step in flight (the task is between two steps), the pause is applied at
once, and the line says so:

```text
stop signal: the task pauses now: no step was in flight
```

A step still running LIM-O1 less one second after the signal (4 seconds) has
what can be undone interrupted: its model request, a read, a write inside the
workspace (its changes are rolled back). The process says so once the step has
ended and the task is paused, never before:

```text
the step was still running 4 seconds after the stop signal, so it was interrupted; the task is paused
```

When the step had written changes that were rolled back, the line says it:
`..., so it was interrupted, and its workspace changes were rolled back; the task is paused`.

The line is said only when the step it is about ended interrupted. A step that
finished by itself while the grace passed (its action was done and only the
store's writes were left, on a slow disk) is not said interrupted: nothing of
it was, the task pauses at the next boundary, and the action is `succeeded`.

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
in flight it waits too, and says so: `waiting for the action in flight to
finish: mimlys cannot tell whether it can be undone; press Ctrl-C again to
interrupt it anyway`.

The wait ends when the action ends by itself, or at its own deadline (60 seconds
for an external tool unless the declaration says otherwise; a host tool's
`timeout_ms`). If the deadline ends it, what it did is unknown (see below), and
the task halts instead of pausing. Otherwise the task pauses.

A second signal interrupts that action anyway (`stop signal: interrupting
<tool> although it cannot be undone`). With no such action in flight it cancels
the task.

**A signal while the task is being created** (the request that starts a task can
take long when the scope is large: it copies it). There is no task to pause yet,
so the first signal is said at once, and taken when the task exists: it pauses
at its first boundary, never running on unasked.

```text
stop signal: the task is being created; it pauses as soon as it exists (press Ctrl-C again to leave now)
```

(The commands that continue a task say `the request is being handled; the task
pauses as soon as it is started`.) **From 0.16 every command that sends a request
that changes something listens while it is in flight**: `run`, `task new`, `demo`,
`task resume`, `approve`, `reject`, `answer`, `grant`, `revoke`, `task pause`,
`task cancel`, `task delete`, `task prune`, `promote` and `rollback`, also with
`--detach` and `--hold`, embedded or served. A command that follows no task
(`task cancel`, `task pause`, `task delete`, `promote`, `rollback`, `--detach`,
`--hold`, and `grant` and `revoke` with `--json`) says only what is true:

```text
stop signal: the request is being handled (press Ctrl-C again to leave now)
```

`grant` and `revoke` follow the task they change, a running one included (not
under `--json`), so their first signal is the task's own: the task pauses. For a
task that is running, whose request waits for the step in flight, the line says so:

```text
stop signal: the request waits for the step in flight; the task then pauses (press Ctrl-C again to leave now)
```

**`task prune` sends no deletion after the first signal (from 0.16).** The
deletion in flight finishes, and a signal that comes between two deletions stops
the run before the next. The tasks not reached are `untouched` in its report, and
it exits 1 with the error kind `interrupted` (no `detail.request`: nothing was
left in flight). Its first line is said once for the whole prune:

```text
stop signal: the deletion in flight finishes and no other task is deleted (press Ctrl-C again to leave now)
```

A signal that comes between two deletions says no line of its own: the closing
message says that a stop signal stopped the prune. A signal during the last
deletion leaves nothing unreached, and the prune ends as it would have (exit 0).
A deletion cannot be undone, so a Ctrl-C that meant to keep the tasks keeps them.
A second signal while a deletion is in flight leaves at once, as above.

A signal that came just before the request was sent is said when it is sent, and
is the first. The commands that only read (`status`, `task show`, `task list`,
`events`, `metrics`) have nothing to leave, and a stop signal ends them as it
always did.

A second signal while the request is still in
flight ends the command at once, within LIM-O1, with exit code 1, and says so.
**Under `--json` it writes one document first (from 0.16),** error kind
`interrupted`, whose message is the line it says on standard error and whose
`detail.request` is the id the request was sent under (the `request_id` of the
events it wrote, when it took effect):

```json
{"error": {"kind": "interrupted", "message": "stop signal: leaving now; ...", "detail": {"request": "<id>"}}}
```

Before 0.16 a second signal wrote no document. A closed standard output does
not stop the command from leaving.
What it leaves depends on how far the creation had come, and a task is there only
whole: its record, its grants, its events and the snapshot it starts from are
written together, or not at all (from 0.16).

- **With no daemon,** the command's own process is the one that ends. If the
  creation had not yet been recorded, there is no task, and what is left is
  what a refused creation leaves: the copy of the scope that no task claims in
  the data directory (`mimlys task prune` lists it as `no task: left by a
  refused creation` and removes it, and nothing removes it unasked), and, if
  the copy had been snapshotted, snapshot files that the next command that
  writes undoes. If the creation had been recorded, the task is there, with
  its starting snapshot: `created`, or `running` and recovered by the next
  command that writes, as is any task a process left running. A task made by
  a release before 0.16 and killed between its record and its snapshot is
  `created` without that snapshot; the commands that need it say so and name
  `mimlys task cancel`, then `mimlys task delete`.
- **With a daemon,** the daemon goes on with the request, and `mimlys task list`
  shows the task once it exists.

### When an outcome is unknown

An action that cannot be undone, and whose end mimlys decided rather than the
tool, has an unknown outcome. That is the case when it was interrupted by a
second signal, when it reached its deadline or a resource limit, when its
worker died, and when the connection to its server was lost after the call was
sent. The action's status is then `unknown` (never `failed` or `cancelled`,
which would say that nothing happened), nothing is restored, and the task is
`halted` with `unknown_outcome`. The model is not asked to try again. The action
is named, in the text and in `unknown_actions` of the JSON, so that you can check
what it did before you resume:

```text
outcome unknown: action <id> (<tool>, <effect>) did not finish by itself and cannot be undone; check what it did before relying on it
```

`unknown_actions` lists such an action for the whole life of the task, a resume
included: resuming does not tell what the action did. A workspace write that
reaches its deadline is not in this case: it is `failed` and rolled back, as
before.

`mimlys task cancel` ends a task `cancelled` as asked; an action it finds
interrupted that cannot be undone is recorded and named in the same way. A
question the task was waiting for is `withdrawn`, and an approval it was waiting
for is `invalidated` with the reason `task_cancelled`, in the same write as the
state (from 0.16). The process exits after the state is persisted.

`mimlys task show` of a task that a release before 0.16 left waiting for an
approval that was already decided prints one line under the state: `its approval
was already decided: its last write was interrupted (by a release before 0.16).
Cancel it: mimlys task cancel <task>`. `--json` shows the store as it is.

## JSON output

`--json` prints one value on standard output. Field names are part of the
contract (REQ-CLI-004):

| Command | Value |
|---|---|
| `run`, `task new\|show\|resume\|pause\|cancel`, `approve`, `reject`, `answer` | `{task, pending_approval, pending_question, plan, grants, unknown_actions, waiting?, stalled? (from 0.15, `{error}`, only through a daemon that has no step to run the task), effort, cost}` (`effort` is `{level: quick \| standard \| deep, chosen_by: user \| default \| fork, envelope: {backend, steps, deadline_ms, context_chars?, recent_steps}}`, the level and what the task runs with, every key resolved at creation but `context_chars`, which is there only when the level sets it (absent, the task's budget is its backend's as the configuration has it at each step; present, the level's, bounded by the backend's); a task recorded before 0.13 reads as `standard`, `chosen_by: default`, with the envelope of its own budgets and no `context_chars`; the task record in `task` has the same `effort` (absent in a record of 0.12), and so has the `task.created` event; `cost` is `{steps_used (the steps counted against the budget), steps_decided (the steps decided, the one that ends a task included), steps_envelope, steps_limit, elapsed_ms, deadline_envelope_ms, deadline_limit_ms, model_ms, context_chars? and context_source? (`task show` only: the context budget in force as the configuration is now, the same as its `context` line, and whose it is, `level` or `backend`; absent for a level that sets none when its backend is no longer configured), prompt_tokens?, cached_tokens?, completion_tokens? (only where a backend reported them), backends: [{backend, model?, steps}]}`, where each `limit` is the envelope's, or what `resume --extend-steps` and `--extend-deadline` made of it; each step records the `backend`, `model` and `transport` it was decided with, absent in a step recorded before 0.13) (`plan` is the plan in force of every task, `{task_id, version, steps, created_at}`, or `null`; from 0.13 the task record has `plan_first: true` when it was created with `--plan-first` and `plan_approved: <version>` once a plan is approved, both absent otherwise, and a task that waits for its plan is `state: waiting_user`, `wait_kind: plan`, `pending: {pending: plan, version}`) (`waiting`, only for a `running` task whose execution waits for a slot or whose model request waits for the engine's gate: `{reason: admission \| engine, limit, taken, holders: [pid], since, url? (engine)}`): the task record with its `state` (`created`, `running`, `waiting_user` + `wait_kind`, `paused`, `halted` + `halt_reason` (+ `halt_detail` for a halt `policy`: `{rule: remote_backend_forbidden, backend, profile}`, `{rule: completion_check_refused}` or, from 0.15, `{rule: profile_not_in_policy, profile}` (the task's profile is no longer in the configuration); a halt `backend_unavailable` of a task whose backend is no longer configured carries `{rule: backend_not_configured, backend, configured: [names]}`, and of one whose backend is configured but cannot be made `{rule: backend_unusable, backend, reason}`, in the view and in the state change), `recovering`, `completed` + `completion`, `failed` + `reason`, `cancelled`), `counters`, `budgets`, `versions` (the policy hash, `decision_schema_version`, `event_schema_version`, `action_schema_version`, the tool-definition hashes, `runtime_version`, the backend, the imported tools), `scope`, `profile`; `unknown_actions` is `[{action_id, tool, effect}]`, the actions whose outcome is unknown (found running at a restart, or an action that cannot be undone and that mimlys, not the tool, ended: interrupted, past its deadline or a limit, its worker or connection lost), empty when none |
| `task list` | `[{task_id, goal, state, created_at, updated_at, stalled?}]`; `stalled` (from 0.15) is `{error}`, the failure of the step, and only on a task that a daemon says no step runs (the store's `state` stays `running`) |
| `grant`, `revoke` | the grant: `{grant_id, task_id, kind, issued_by, issued_at, expires_at, status}` |
| `events` | `[{position, record: {event_id, at, actor, …, task_id, step_id, action_id, policy_hash, event, …}}]` |
| `metrics` | `{tasks_by_state, events_by_name, rejections_by_code, denials_by_reason, denials_by_grant_kind, halts_by_reason, approvals_by_decision, plan_approvals_by_decision?, actions_by_status, admission_wait_ms, admission_waits, line_wait_ms (from 0.14), line_waits (from 0.14), engine_wait_ms, engine_waits, context: {measured_steps, context_chars_avg, prefix_ratio, compression_ratio, over_budget_steps, compressed_steps, dropped_steps, model_ms_avg, prompt_tokens, completion_tokens, cached_tokens, chars_per_prompt_token}, by_effort? (from 0.13: `{quick?, standard?, deep?}`, each `{tasks_by_state, steps, model_ms, prompt_tokens, cached_tokens, completion_tokens}`, only for a level a task is at; a task recorded before 0.13 is `standard`; with `--task`, the task's own level alone)}` |
| `status` | `{ready (boolean: a task can run now), reason? (absent when ready: `configuration_invalid`, `no_backend`, `backend_unavailable`, `model_not_listed`, `daemon_differs` or `store_in_use`), next (one sentence), effort: [{level, configured (false: a task at this level is refused for want of a key), allowed (false: the default profile's effort_max forbids it), effort_max? (the default profile's bound and what sets it), backend, model?, steps?, deadline_ms?, context_chars?, recent_steps? (the keys the level sets, shipped or configured)}] (the three levels, in order), store: {state: free \| in_use \| recovery_pending \| absent \| lock_untested, holder?: {pid, since}}, version, backends: [{name, kind, model?, locality, error? (why the backend cannot be used as configured; then the probe's keys that follow are absent), reachable, model_listed?, resident (true, false, or null for unknown), decision_transport (tool_calls \| envelope; null while unresolved), transport_reason?, parallel_tool_calls?, structured_output? (envelope transport only), fell_back, detail? (a fixed word: `model_not_listed`, `timeout`, `transport`, `status:NNN`, `response_shape`, `redirect:HOST` for a redirect that was not followed, …), context_tokens (the engine's context length; null when it reports none), context_engine? (`llama_cpp` or `ollama`, the engine whose answer it was; present for an Ollama with an unknown context), context_slots? (llama.cpp: the slots its `-c` is shared among; `context_tokens` is per request), context_needed_tokens (null for the fake backend), last_probe (null, or the record of `mimlys model probe`: {class, detail?, steps, model_ms_per_step?, transport?, model?, at})}] (one entry for each configured backend, `default` first), backend (the entry named `default`, the same object; **deprecated**, kept until the release that prepares 1.0; null when no backend is named `default`), tier, clauses, unavailable_clauses, created? (the tasks that were created and have not started: held on purpose, or left by a daemon that ended before its line started them; absent when there is none), cpu? (the CPU part of clause C: `{state: enforced \| best_effort \| unavailable, primitive?, reason?}`; never part of the tier), running, pending, mode (from 0.14: `embedded` or `served`), daemon? (when `served`: {pid, version, socket, started_at, uptime_secs}; from 0.15, of a daemon that holds the store and does not answer, {pid, answers: false, state: "starting_or_ending"}), data_dir, data_dir_in_temporary_directory, permissions_migration_pending? (Windows; only while the first start of 0.11 has not finished moving the container's permissions), config, engine_version, interpreters, servers: [{name, state: running \| unavailable \| not_started, detail?, revision?, server_name?, server_version?, instructions?, tools, unavailable: [[tool, reason]], undeclared, declared? (only when `not_started`), list_changed}], host_tools: [{name, command, network, allow_paths? (only when the declaration says `allow_paths = true`), unavailable?}], read_set, dependency_step_read_set_extra, recovered (always empty: `status` recovers nothing), machine: {registry? (the directory), admission: {state: ready, not_yet_used? (true while the registry's directory is not there yet)} \| {state: unavailable, reason}, slots: {limit, taken}, runtimes: [{pid, data_dir, task_id?, state: running \| waiting, holds? (slot \| engine_gate), waiting_for? (admission \| engine), behind? ([pid]), limit?, since}], engine_gates: [{url, in_flight, limit, holders: [pid], waiting: [pid]}], stale_entries}}`; under the `tool_calls` transport an MCP tool the model cannot see for its function name (invalid, or equal to another tool's) is listed in its server's `unavailable` with the reason `function_name_invalid` / `function_name_collision`, not in `tools`; `clauses` values carry `primitive` when enforced or best effort; `clauses` maps `filesystem`, `network`, `environment`, `termination`, `privilege`, `memory`, `count` to `{state: enforced \| best_effort \| unavailable, reason?}` |
| `demo` | `{demo_dir, kept, task_id, outcome (`completed`, `rejected`, `halted`, or `stopped` when a stop signal ended it), promoted, patch}`: one document, and nothing else on standard output |
| `init` | `{path, engine (`llama-server`, `ollama`, `other` or `none`), url, model, look (`not_asked`, `no_answer` or `answered`), models_listed, interpreter (`installed`, `present` or `skipped`), probe (the class `model probe` records, `unreachable` when the engine did not answer the probe, or `skipped`)}`; `url` and `model` are null for "none yet"; `look` says whether the engine was looked at and answered, and `models_listed` is the list of models it gave when `look` is `answered`, and null otherwise |
| `model probe` | `{probed: [{backend, class, detail?, steps, model_ms_per_step?, transport?, model?, at}], left_out: [{backend, host?}], not_measured: [{backend, reason, class? (`unreachable`, for an engine that did not answer)}], stopped: null \| {backend, not_probed: [name]}}`; `probed` is in the order probed, each entry the record written to `probe-results.json` with its backend's name (`detail`: how an `incomplete` or `plans_only` probe ended); `host` is the host of the URL of a remote backend left out, never the whole URL |
| `interpreters list` | `[{language, sha256, module, installed, build}]` |
| `interpreters install` | `{language, module, sha256}` |
| `task show` (and `run`, `task new`, …) also carry | `snapshots: [{snapshot_id, reason, manifest_hash, bytes, files, created_at, action_id?, project_root?}]`, `promotions: [{promotion_id, backup_snapshot, project_root, files, applied_at, reversed_at?, state (applying, applied or failed), after?, reason?, restored? (written only when false)}]`, `unreadable`, `unreadable_kind?` (while the task is halted `workspace_unreadable`: the path, and the kind of the failure when its cause was not a refused permission), `rollback_failed` (written only when `true`: the task halted after the rollback of its workspace failed, so the workspace was not rolled back), and, while an approval waits, `pending_approval.arguments: [{name, value, resolved?}]` (every argument as the card shows it but in full; `resolved` for a path parameter), `footprint: {workspace_bytes, snapshots, object_bytes_exclusive, object_bytes_shared, blob_bytes, promotions}` |
| `task list` | `[{task_id, goal, state, created_at, updated_at, footprint}]` |
| `task output` | `{task_id, action_id, execution_id, tool, attempt, attempts: [{attempt, execution_id, status}], copies: [{kind: result \| stdout \| stderr, bytes, cut, source: blob \| excerpt \| full_payload \| payload, flag, capture_cut, captured_bytes?, copy_cut, unavailable?: no_streams \| not_kept \| removed}]}`; `attempt` is the one shown and `attempts` lists every attempt the action has, each with its execution and the status its observation records; `bytes` is the size of the whole copy (a stream's text as UTF-8, a result as compact JSON) and `cut` says whether the model read a cut of it; `capture_cut` says whether the tool printed more than mimlys keeps, so that the whole copy is itself a cut of what it printed, and `captured_bytes`, present then, is how many bytes were kept; `copy_cut` says whether the stored copy is itself cut at its bound, which only a redaction that lengthens the text past three times the bound can do (a secret printed over and over), and is `false` for a copy that is whole; the text index lists the attempts only when the action has more than one, and `attempts` always lists them; `bytes` and `source` are `null` and `unavailable` says why when the copy cannot be shown. With a flag: `{task_id, action_id, execution_id, tool, attempt, kind, bytes, cut, source, capture_cut, captured_bytes?, copy_cut, text}` (`result` in place of `text` for `--result`), and no terminal rule applies: the text is the string exactly |
| `daemon status` | `{daemon: {running: true, pid, version, started_at, uptime_secs, socket, config_hash, same_configuration, clients, connections, running_tasks, queued: [{task_id, behind, running_since}], waiting_user, stalled?, log, idle_secs, log_tail}}` (`stalled`, from 0.15, is `[{task_id, error}]` and absent when no task is stalled); with no daemon, `{daemon: {running: false}}`; from 0.15, of a daemon that holds the store and does not answer (it is starting or ending), `{daemon: {running: true, answers: false, state: "starting_or_ending", pid, log, log_tail}}`, exit code 0. `answers` is absent when the daemon answers |
| `daemon stop` | `{daemon: {running: false, pid, paused, queued, stalled?, also_stopped?}}`; `pid` is the daemon that was asked, `also_stopped` (left out when empty) the processes of the daemons that took the store while it ended and were stopped too, and `paused` and `queued` hold the tasks of all of them; **`stalled` (from 0.15, left out when empty) is `[{task_id, error}]`: the tasks no step ran, each with the failure of its step, which stay `running` for the next start to recover and are in neither `paused` nor `queued`**. With no daemon: `{daemon: {running: false}}`, and `holder_pid` beside it (null when it cannot be read) when a command that runs embedded holds the store. When the store is still held after the wait: `{daemon: {pid, paused, queued, stalled?, also_stopped?, holder_pid}, error}`, exit code 1, with no `running`; `holder_pid` is null when it cannot be read, and `pid` is left out (with `paused` and `queued` empty) when no daemon answered the stop. `daemon restart` then gives the same with `restarted: false` |
| `daemon restart` | `{daemon: {restarted: true, resumed: [task ids], back_in_line: [task ids], stalled?}}`; **`stalled` (from 0.15, left out when the stop found none) is `[{task_id, error, state, halt_reason?}]`: each task the stop found stalled, with `error`, the failure the stop reported, and `state` and `halt_reason`, the task record's as read after the start (a recovery leaves it `halted` with `halt_reason: recovered` or `unknown_outcome`, or `running` again under `recovery.auto_resume`, which has no `halt_reason`), **and `stalled_again: {error}` beside `state` for a task the start drove and whose step failed again** (`{error}` is the shape of `task show --json`'s `stalled`; absent otherwise)**. An entry whose task could not be read after the start has no `state`, and the failure is said on standard error. A stalled task is in neither `resumed` nor `back_in_line`. A restart that failed is the stop's report above, with `restarted: false` |
| `runtime reap` | `{registry, reaped: [{entry, kind (slot \| gate), pid, data_dir, since, reason}]}`; `kind`, `pid`, `data_dir` and `since` are null for a file that could not be read |
| `status --storage` | `{path, filesystem: {name?, reflink: yes \| no \| unknown}, bytes: {working_trees, snapshot_objects_exclusive, snapshot_objects_shared, blobs, interpreters, database, temporary, total}, tasks: [{task_id, state, goal, created_at, updated_at, age_seconds, working_tree, snapshot_objects_exclusive, blobs, total}], unreadable_manifests, demos_left?, demos_kept?}`; `tasks` is every task, the one that frees most first; `age_seconds` counts from `updated_at`; `demos_left` and `demos_kept` are each a list of `{path, bytes}` (the demos a stopped `mimlys demo` left, which the next demo removes, and the ones kept with `--keep`, which only you remove) and are left out when empty |
| `task prune` | `{tasks: [{task_id, state, age_seconds, footprint, kept?}], total_bytes, confirmed, audit, deleted: [{task_id, footprint}], freed_bytes, failed?: {task_id, error}, untouched, left: [{task_id, paths}], no_task: [{name, bytes, reason}], no_task_removed: [{name, bytes, reason}], no_task_left: [{name, paths}]}`; `kept` is `promotion reversible`; `no_task` lists the directories of `workspaces` that no task refers to (`reason` is `no task: left by a refused creation`), `no_task_removed` those that were removed and `no_task_left` those with paths that could not be removed (the next `task prune` lists what remains; the exit code is 1); `total_bytes` and `freed_bytes` count them with the tasks; `left` names the deleted tasks that have files left, which the next start removes (a task listed there is also in `deleted`; its footprint is not counted in `freed_bytes`); when it did not finish, or `left` is not empty, the same object is printed and the exit code is 1; **a stop signal (from 0.16) ends it so**: the tasks not reached are in `untouched`, and the error object has the kind `interrupted` and no `detail.request` |
| `rollback` | the snapshot record, or the promotion record when reversing; `restored` is `false` on a failed promotion whose restore from the backup failed, until `rollback --promotion` restores the project |
| `promote` | `{plan: {task_id, base_snapshot, current_hash, changes: [{path, kind, bytes}], excluded, text_diffs}, applied, promotion?}`; a conflict is the error `conflict` with `detail.paths` |
| `task delete` | `{footprint, deleted, audit?}` |
| `toolchain revoke --all` | `{removed: [{path, source: runtime \| user, found_by: record \| scan}], failed: [{path, reason}], profile_deleted, record_deleted, per_task_entries? (Windows; only when there were per-task entries to remove): {removed, failed: [{path, reason}]}}`, and `daemon?: {stopped: true, pid, paused, queued, stalled?, also_stopped?}` when a daemon ran it and stopped to do so (Windows; absent otherwise); on a partial failure the same object is printed and the exit code is 1. When the store is still held after that stop's wait, `daemon` is `{pid, paused, queued, stalled?, also_stopped?, holder_pid}` with no `stopped`, and the exit code is 1 (`unavailable`, component `daemon`, as for `daemon stop`) |
| `check` | `{ok, config_path, data_dir, data_dir_in_temporary_directory, config, default_backend, deprecations, external_tools, undeclared_external_tools, host_tools, host_tools_allow_paths}` (`config.backends` is the table of backends, a version-1 file's `[backend]` being `backends.default`; `default_backend`: whether a backend is named `default`; `deprecations`: `["config_version_1"]` for a version-1 file; `host_tools_allow_paths`: the names of the declarations with `allow_paths = true`) |
| any error | `{"error": {"kind", "message", "detail"}}` with kind from `invalid_request`, `not_found`, `state`, `denied`, `conflict`, `unavailable`, `interrupted`, `internal`; **`interrupted` (from 0.16, exit code 1) is only what a stop signal says when it ends a command before its work was done:** a second signal that leaves a request in flight, with `detail.request`, the id the request was sent under; or the first signal of `task prune`, which sends no deletion after it, with **no** `detail.request` (nothing was left in flight; its report is beside the error); the runtime and the daemon never answer with it; **every `unavailable` carries `detail.component`**, which names what could not be reached: `model_backend` (the model backend), `tool_provider` (the tools' provider), `permissions` (the permissions of a directory mimlys writes could not be applied: another runtime holds their lock, or it cannot be taken; Windows), `download` (an interpreter download that failed, or one whose file is not the pinned build, with `url` and `last_status` beside it where there is one) or `daemon` (from 0.15: a daemon that this command cannot use, because it does not answer, the connection was lost and not made again, it refuses the request, or it runs another version, configuration or secret; the message names `mimlys daemon status` or `mimlys daemon restart`: what a restart or a wait can help); a script can match on the word. **From 0.15, a daemon that went away under a request** adds `detail.reason`: `not_sent` (none of the request left, so it did nothing; it can be run again) or `answer_lost` (it was sent and may have taken effect; the message names the command that shows whether it did). **`denied`** is also what mimlys refuses on purpose, for safety, and a restart does not change: a place on this machine that it cannot keep private (a data directory that another account owns, a link where mimlys's own directory must be, a registry directory or a socket that fails the daemon's own check), with `detail.reason: "untrusted_place"` and `detail.path`; **a process of another account at the daemon's address** (a daemon of another account, or a server that took the pipe's name), with `detail.reason: "untrusted_peer"`, the message naming the account where the system gives it and **no `mimlys daemon restart`**, which cannot help; and the daemon's refusal of a request from its own tree (a tool run by a task) or from a client whose process id the system did not give, with `detail.reason` `own_tree` or `no_peer_pid` (the reason the daemon's `daemon.refused` event records). **`conflict`** has the keys of what it is with: `detail.paths` (the files of a promotion or a rollback that you edited), `detail.holder_pid` (the process that holds the store) and, **from 0.16, `detail.with`: the id of another task that holds what was asked**, as a string. It names the task that holds an overlapping scope (a halted source of a fork included), the task that holds the one place to run (LIM-X1), and the running task a `model probe` waits behind, in the daemon too. It is **absent** when the conflict is with the task's own step, cancel or request, and when it is with a process (`holder_pid`) or with files (`paths`); the message does not change. **`state`, for a decision that names what is no longer pending** (from 0.16: `approve` or `reject` with `--approval` or `--plan`, and every key at a card), has `detail.state` (the task's state), `detail.pending` (what it waits for, as `task show --json` gives it, while it waits) and, when another request or plan waits now, `detail.approval_id` or `detail.plan_version`; nothing was decided. **`invalid_request`** is also a socket path past the system's limit (the remedy is yours: a shorter runtime directory). **What a daemon says of its own failure keeps its kind:** an error that the daemon answers a request with (`model probe`, `toolchain grant`, `revoke`) has the kind, the component and the detail keys the daemon gave, and a daemon that did not start (`daemon start`, or the start of `serve = "on_demand"`) has the kind its own process gave (`invalid_request` for a configuration it could not load, `denied` for a place it refuses), and `unavailable` with `detail.component: "daemon"` only when the process ended without saying one. **`internal`** is a defect of mimlys, or a failure of this machine that it did not expect; its message on the terminal ends with what to do, once (report it, with the output of `mimlys --version` and `mimlys status --json`), and `message` in `--json` does not repeat it. **A command whose document is a report of its own** (`model probe`, `task prune`, `toolchain revoke --all`, `status` of a configuration that does not load, and, from 0.15, a `daemon stop` or `daemon restart` that found the store still held, or a `toolchain revoke --all` whose stop did) carries the same `error` object beside its report when it exits 1, so that a script reads the kind of every exit 1 in one place; no field of the report changes |

### Words a newer release wrote

A record that a newer mimlys wrote can hold a word this release does not know: an event
name, a state, a wait kind, a halt, failure or rejection reason, an action's status or
effect, a grant's kind. A command that reads shows the record as it was written and marks the
word; it never fails for it (REQ-MAIN-006). Input from outside the store (the configuration,
the model's reply, a tool's result) keeps refusing a word it does not know.

- **In text,** the word is followed by `(unknown to this release)`: `state     quarantined
  (unknown to this release)` in `task show` and `task list`, `session.attached (unknown to this
  release)` and `reason=needs_review (unknown to this release)` in `events`, the metric's line in
  `metrics`, and the task in `status`. A record `task show` cannot read (an action whose status is
  new) is listed after the others, by its kind, its id and the word; the records that read are
  shown as always.
- **In `--json` there is one rule.** The field is as written, and the object that holds a word
  this release does not know has the key `unknown_to_this_release`: a list of `{field, word}`,
  `field` being the name of the field that holds the word (`event`, `state`, `wait_kind`,
  `reason.failure_reason`, `pending.pending`; for a list or a map, the field that holds it). A
  record with no such word never has the key. So: in `events`, the key is in `record`; in
  `task list`, in the row; in `task show`, in `task` (the record as written) when the task's own
  record holds the word, and `unknown_records: [{kind, key, record}]` lists the other records of
  the task that hold one, each with the key in `record`; in `metrics` and `status`, in the object
  itself, with `field` the group (`events_by_name`, `tasks_by_state`, `halts_by_reason`,
  `rejections_by_code`, `approvals_by_decision`, `actions_by_status`) or the field of the status
  (`pending`, `unknown_state`); in `task prune`, `newer_tasks: [{task_id, record,
  unknown_to_this_release}]`. In `status`, `pending` has the word as written for a task that waits
  for a kind this release does not know, and `unknown_state: [[task_id, word]]` lists the tasks
  in a state it does not know.
- **A command that would change or run the task refuses it,** with error kind `state`, naming the
  word and saying that the release of mimlys that wrote it is needed (see
  [Storage](./storage.md#going-back-to-an-older-release)).
