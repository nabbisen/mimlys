# When something goes wrong

mimlys tells you what is wrong in plain words, names the setting or the path it concerns, and gives one next step. This page lists the messages a newcomer meets first, **in the words mimlys prints**, and what each asks of you.

How to read the samples. A sample is a whole line, or the lines said, as printed. The parts in angle brackets (`<url>`, `<path>`, `<pid>`, `<id>`, `<time>`, `<n>`, `<limit>`, `<host>`, `<names>`, `<model>`) are filled in by mimlys; every other word is exactly what it prints. An error is printed as `error (<kind>): <message>`, and a sample of an error shows that beginning. One sample is a tail, and says so.

Start with the command that answers most of them:

```sh,tested,both-shells
mimlys status
```

Its first two lines are `ready: yes` or `ready: no (<why>)`, then `next: <one step>`. `mimlys status --json` has the same as `ready`, `reason` and `next`, for a script; [the command line](./reference/cli.md) describes the rest of what `status` prints. `mimlys check` validates your configuration file and prints it as mimlys reads it.

```sh,tested,both-shells
mimlys check
```

`status` says the first reason that holds, in this order, and the sections that follow are in the same order: [the configuration does not load](#does-not-load), [no model is configured](#no-model-is-configured), [the engine does not answer](#does-not-answer), [it does not list the model](#does-not-list-the-model), [the daemon runs another version, configuration or secret](#the-daemon-runs-another-version-configuration-or-secret), and [the store is in use](#the-store-is-in-use). With `--json`, `reason` is `configuration_invalid`, `no_backend`, `backend_unavailable`, `model_not_listed`, `daemon_differs` or `store_in_use`.

## The kinds of error

An error line begins `error (<kind>):`. The kind tells you whose turn it is. There are eight:

- **`invalid_request`:** something you can fix: a setting, a path, a flag, a name or a number that does not fit, a file that is there already, a model that is not configured.
- **`not_found`:** what you named does not exist: a task, an action, a snapshot or a grant. Look at the id.
- **`state`:** the command does not fit the task as it is now: for example, you approve when nothing waits for approval, or you decide a request that is no longer pending. `detail.state` says what the task is.
- **`denied`:** mimlys refused on purpose, for your safety: a grant or a budget beyond what your configuration allows, a place it will not use because it cannot be kept private (a data directory that another account owns), or a process at the daemon's address that is not of your own account.
- **`conflict`:** something else holds what the command needs: another runtime (the store), another task (a project folder), or you (files of your project that changed since the task began, when you promote or reverse a promotion; `detail.paths` names them).
- **`unavailable`:** something mimlys needs does not answer: a model engine, a download, the daemon. `detail.component` says which.
- **`interrupted`:** a stop signal ended the command before its work was done. Under `--json` it is the one document the command writes, and `detail.request` holds the id the request was sent under, so that you can look whether it took effect (`mimlys task list`, `mimlys events <task>`); see [Signals](./reference/cli.md#signals).
- **`internal`:** a defect of mimlys, or a failure of the machine that it did not expect. Only this kind asks you to report it; see the last entries.

The JSON form of an error, and the exit codes, are in [the command line](./reference/cli.md).

## "does not load"

```text
ready: no (the configuration at <path> does not load)
next: correct <path> as the error says (`mimlys check` shows it again)
```

The configuration file has an error, which `mimlys check` shows again. Correct the file; mimlys never edits it.

## "no model is configured"

You see, from `mimlys status` on a fresh install:

```text
ready: no (no model is configured: the default backend is a fake one without a script)
next: run `mimlys init`: it writes a configuration for your model
```

and from `mimlys run`, when there is no configuration file:

```text
error (invalid_request): no backend to decide with: there is no configuration file at <path>, and the built-in defaults have no model: run `mimlys init` to write one for your model, or `mimlys demo` to see mimlys work without one
```

Nothing is broken. mimlys has no model to ask. Run `mimlys init` ([Getting started](./getting-started.md#5-your-model)), or `mimlys demo` to see it work without one.

If a configuration file exists already, `init` never edits it, so the `next` line names the file and what to put in it:

```text
next: configure a model: put `[backends.default]` with `kind = "openai_compatible"`, `url` and `model` in <path> (the book: Your model, "A local model")
```

[Your model](./model.md) shows the section. Two other lines of `ready: no` are of the same kind: `` no backend named `default` is configured ``, and `the default backend cannot be used: <why>`, whose `next` says to fix `[backends.default]` as the backend line below it says.

## "does not answer"

```text
ready: no (the engine at <url> does not answer)
next: start the engine, or correct `url` in [backends.default] (`mimlys check` shows the file)
```

The model engine is not running, or not at that address. Start `llama-server` or Ollama, or correct `url`. mimlys asks within five seconds; an engine that is still loading its model may need a moment, then `mimlys status` again.

## "does not list the model"

```text
ready: no (the engine at <url> does not list the model `<model>`)
next: set `model` in [backends.default] to one the engine lists: <names>
```

The engine answers, but not with that name. Copy one of the names it lists into `model`. When the engine lists none, the line says `` the engine lists no model: load one in it, then run `mimlys status` again ``.

## The daemon runs another version, configuration or secret

A daemon reads your configuration once, when it starts. The line says how it differs, in one of three ways:

```text
ready: no (the daemon (pid <pid>) that serves this data directory runs mimlys <its version>, and this is <this version>, and would refuse what changes state)
ready: no (the daemon (pid <pid>) that serves this data directory runs another configuration than this file, and would refuse what changes state)
ready: no (the daemon (pid <pid>) that serves this data directory was started with another value of `<name>` than the one now set, and would refuse what changes state)
```

and the same `next` for all three:

```text
next: run `mimlys daemon restart`: the daemon then reads this version, configuration and secrets, and the tasks it paused are resumed
```

After you edit the file, change a secret or install a new release, restart the daemon ([the daemon](./running-as-a-daemon.md)). A daemon of another version refuses every request but `stop`.

## "the store is in use"

Another mimlys process holds your data directory for writing, usually a task running in another terminal. `status` says:

```text
ready: no (runtime <pid> of yours holds the store)
next: wait for runtime <pid> to finish (`mimlys status` shows what it runs), then run again; a task can be followed meanwhile with `mimlys events <task> --follow`
```

and a command that writes says:

```text
error (conflict): the store is in use by runtime <pid> since <time>: a command that writes (a task, a scope, a record) does not run beside another runtime of this data directory; run it when that runtime has ended
```

Wait for it, or follow it from here with `mimlys events <task> --follow`; commands that only read (`status`, `task list`, `task show`) work meanwhile. When the system does not name the process, the lines say `another runtime` in its place. [Running several tasks](./several-tasks.md) says why, and how a daemon changes it.

## "holds an overlapping scope"

You run a task on a folder, and mimlys refuses:

```text
error (conflict): task <id> is paused and holds an overlapping scope; resume it with `mimlys task resume <id>`, or end it with `mimlys task cancel <id>`
```

Another task of yours still holds that folder, or one inside it, or one around it. mimlys lets one task at a time hold a folder, so two tasks never write to the same files. The line names the task and its state in words, and what you can do with it, and always ends with `` or end it with `mimlys task cancel <id>` ``, which frees the folder:

- **`paused`:** a run that was cut off (a closed terminal, a lost connection) leaves its task paused, and nothing is lost. The line says `` resume it with `mimlys task resume <id>` ``.
- **`waiting for you`:** the task stopped to ask you something, an approval or a question. The line says `` answer it as `mimlys task show <id>` says ``.
- **`running`:** it is working now, in another terminal or in the daemon. The line says `let it finish`.
- **`halted`:** mimlys stopped it, for a limit or a rule. The line says `` resume it as `mimlys task show <id>` says ``, and `task show` says why and how to go on.
- **`created and not started`:** the task was made with `--hold`. The line says `` start it with `mimlys task resume <id>` ``.
- **`recovering after a restart`:** mimlys is finishing what a restart left. The line says `wait for it`.
- **`in a state this version of mimlys does not know`:** the line says `` see it with `mimlys task show <id>` ``.

A fork of a halted task on the same scope is refused with its own words:

```text
error (conflict): task <id> is halted and still holds this scope, so a fork of it cannot use the same scope; fork with another --scope, or run `mimlys task cancel <id>` first
```

`mimlys task list` shows your tasks and their states. `task cancel` ends a task for good and writes nothing to your project; only `mimlys promote` and `mimlys rollback <task> --promotion` do, and each asks first.

## A task is waiting for you

Without a terminal, a task that needs you stops and prints a line, which is not an error. It has three wordings, for an approval, a question and a plan (the task of a plan-first run):

```text
task <id> is waiting for your approval; run `mimlys task show <id>` then `mimlys approve <id>` or `mimlys reject <id>`
task <id> is waiting for your answer; run `mimlys task show <id>` then `mimlys answer <id> <text>`
task <id> is waiting for your approval of its plan; run `mimlys task show <id>` then `mimlys approve <id> [--note TEXT]`, or `mimlys reject <id> --note TEXT` to ask for another plan
```

Read what it wants with `mimlys task show <id>`, then decide. [How a task runs](./how-a-task-runs.md#plan-first-you-approve-the-plan-before-anything-acts) says what a plan-first task waits for.

## `demo` and `init` refuse

```text
error (invalid_request): mimlys demo asks you twice: run it in a terminal, or add --yes
```

`demo` asks before the write and before the promotion. Without a terminal it cannot ask: add `--yes`.

```text
error (invalid_request): there is already a configuration file at <path>, and init never changes a file: run `mimlys check` to see what it holds, edit it yourself, or write a new one elsewhere with `mimlys init --config FILE`
```

`init` never overwrites. Look at the file with `mimlys check`, edit it, or write another with `--config`.

```text
error (invalid_request): <url> is not on this machine (its host is <host>): init looks only at this machine (localhost, 127.0.0.0/8 or ::1) and never writes an engine elsewhere; for one, see the book: Configuration, "Where a backend is: locality"
```

`init` looks only at your own machine. An engine elsewhere is configured by hand, with the permission the [Configuration](./reference/configuration.md#where-a-backend-is-locality) page describes.

## The daemon's socket path is too long (Linux, macOS)

```text
error (invalid_request): the daemon's socket path <path> is <n> bytes, past the <limit> this platform allows for a Unix socket; it is never shortened. Use a shorter runtime directory (`XDG_RUNTIME_DIR` on Linux)
```

A Unix socket's path has a small limit. On Linux, set `XDG_RUNTIME_DIR` to a shorter directory you own. On macOS the directory is under your home folder (`~/Library/Application Support/mimlys/run`) and cannot be moved: the path is too long only when your home folder's path is very long, and then the daemon cannot be used; run without one (`serve = "manual"`).

## "integrity violation"

```text
error (internal): integrity violation: <rule>: <what was found>
```

A command that opens the store to write, and a daemon at its start, check it first. The line names the rule the store breaks (`integrity_check`, or one of `CONS-01` to `CONS-08`), and every such command refuses until the store is dealt with. The commands that only read (`task list`, `task show`, `events`, `task output`) open the store without the check and still read it.

Keep a copy of the data directory as it is, restore your last backup ([Storage](./reference/storage.md) says that a copy of the data directory made while mimlys is not running is a complete backup), and report the rule's name as `internal` asks (next entry).

## `internal`

An `internal` error line is the only one that ends with these words (shown here from the `;` before them, as a tail):

```text
; if nothing on this machine explains it (a full disk, a directory removed while mimlys ran), report it at https://github.com/nabbisen/mimlys/issues with the output of mimlys --version and mimlys status --json
```

Look first at what the line names (a full disk, a folder you removed). If nothing explains it, report it with the two outputs: `mimlys --version` and `mimlys status --json`. **Do not include a configuration file's secrets or your project's contents.**

## mimlys ended after a defect of its own

When mimlys meets a defect of its own, a place its own code did not expect, outside the places where it can end one request or one execution and go on, it writes two lines on standard error and ends with exit code 101 (a daemon also appends both lines to its log, `logs/daemon.log`). The first says where the panic was. The second says that mimlys ended. Both are JSON, one object to a line, and the words are in their `message` and `what_to_do` fields:

```text
{"fields":{"binary":"mimlys","location":"<source file and line>","message":"a panic of mimlys was not contained","panic_message":"<what the panic said>","thread":"<thread>"},"level":"ERROR"}
{"fields":{"binary":"mimlys","message":"mimlys ended after a defect of its own","what_to_do":"The tasks it was running are recovered by the next mimlys command; `mimlys task list` shows them. Please report the line above."},"level":"ERROR"}
```

"The next mimlys command" there means the next one that writes.

In the first line, `location` is `null` when the panic did not say where. When mimlys finds a lock that a panic left, the first line has the same fields and another `message`: `a lock was left by a panic and mimlys will not use what it guards`. The second line, and the exit code 101, are the same. The `what_to_do` of a daemon says ``The tasks it was running are recovered by the next mimlys command, or by `mimlys daemon start`; `mimlys task list` shows them. Please report the line above.``

It is a defect of mimlys, not of your configuration or your machine. **mimlys ends at once**, because it cannot tell what that place left half done, and your tasks are not lost: a task that was running is `running` in the store until the next `mimlys` command that writes (`mimlys task resume`, `run`, …), or `mimlys daemon start`, which finds it and halts it `recovered`, or `unknown_outcome` naming the action when what was in flight could not be undone: check what it did before you resume. Until then `mimlys task list` shows it `running`. A daemon removes its socket before it ends, and a command that was talking to it gets `unavailable` with `detail.component: "daemon"`.

The code 101 is not one of the covered exit codes (0, 1 and 2; see [the command line](./reference/cli.md)). If the ending is held up for more than five seconds, the process is aborted instead (`SIGABRT` where the system has it), and the code is not 101.

Report it with the two lines and the two outputs that `internal` names; do not include a configuration file's secrets.

A panic inside one daemon request, or inside one execution of a worker, is not this: the request's command gets an error, the execution is a host fault, and the daemon and the task go on.

## If the words are not enough

`mimlys status` shows the whole state; `mimlys events <task>` lists every recorded event of a task; `mimlys task show <task>` shows its plan, grants and what it waits for. Each platform's limits (for example, that on Windows `cargo` cannot run inside the sandbox) are in [What mimlys may do to your machine](./what-mimlys-may-do.md).
