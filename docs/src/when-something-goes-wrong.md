# When something goes wrong

mimlys tells you what is wrong in plain words, names the setting or the path it concerns, and gives one next step. This page lists the messages a newcomer meets first, **in the words mimlys prints**, and what each asks of you. The parts in angle brackets (`<url>`, `<path>`, `<pid>`) are filled in by mimlys; every other word is exactly what it prints.

Start with the command that answers most of them:

```sh,tested,both-shells
mimlys status
```

Its first two lines are `ready: yes`, or `ready: no (<why>)` followed by `next: <one step>`. `mimlys status --json` has the same as `ready`, `reason` and `next`, for a script. `mimlys check` validates your configuration file and prints it as mimlys reads it.

```sh,tested,both-shells
mimlys check
```

## The kinds of error

An error line begins `error (<kind>):`. The kind tells you whose turn it is.

- **`invalid_request`:** something you can fix: a setting, a path, a flag, a file that is there already.
- **`unavailable`:** something mimlys needs does not answer: a model engine, a download, the daemon.
- **`conflict`:** another runtime or task holds what the command needs.
- **`interrupted`** (from 0.16): a stop signal ended the command before its work was done. Under `--json` it is the one document the command writes, and `detail.request` holds the id the request was sent under, so that you can look whether it took effect (`mimlys task list`, `mimlys events <task>`); see [Signals](./reference/cli.md#signals).
- **`internal`:** a defect of mimlys, or a failure of the machine that it did not expect. Only this kind asks you to report it; see the last entry.

## "no model is configured"

You see, from `mimlys status` on a fresh install:

```text
ready: no (no model is configured: the default backend is a fake one without a script)
next: run `mimlys init`: it writes a configuration for your model
```

and from `mimlys run`, when there is no configuration file:

```text
no backend to decide with: there is no configuration file at <path>, and the built-in defaults have no model: run `mimlys init` to write one for your model, or `mimlys demo` to see mimlys work without one
```

Nothing is broken. mimlys has no model to ask. Run `mimlys init` ([Getting started](./getting-started.md#5-your-model)), or `mimlys demo` to see it work without one. If a configuration file exists already, the `next` line names it, because `init` never edits a file: you edit it, with the section the book shows under [A local model](./reference/configuration.md#a-local-model).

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

The engine answers, but not with that name. Copy one of the names it lists into `model`. When the engine lists none, the line says `the engine lists no model: load one in it, then run `mimlys status` again`.

## "does not load"

```text
ready: no (the configuration at <path> does not load)
next: correct <path> as the error says (`mimlys check` shows it again)
```

The configuration file has an error, which `mimlys check` shows again. Correct the file; mimlys never edits it.

## "the store is in use"

```text
the store is in use by runtime <pid> since <time>: a command that writes (a task, a scope, a record) does not run beside another runtime of this data directory; run it when that runtime has ended
```

Another mimlys process holds your data directory for writing, usually a task running in another terminal. Wait for it, or follow it from here with `mimlys events <task> --follow`; commands that only read (`status`, `task list`, `task show`) work meanwhile. [Running several tasks](./several-tasks.md) says why, and how a daemon changes it.

## "holds an overlapping scope"

You run a task on a folder, and mimlys refuses:

```text
error (conflict): task <id> is paused and holds an overlapping scope; resume it with `mimlys task resume <id>`, or end it with `mimlys task cancel <id>`
```

Another task of yours still holds that folder, or one inside it, or one around it. mimlys lets one task at a time hold a folder, so two tasks never write to the same files. The line names the task and its state in words, and what you can do with it:

- **`paused`:** a run that was cut off (a closed terminal, a lost connection) leaves its task paused, and nothing is lost. Resume it with `mimlys task resume <id>`, or end it with `mimlys task cancel <id>`, which frees the folder.
- **`waiting for you`:** the task stopped to ask you something, an approval or a question. Answer it as `mimlys task show <id>` says, or end it with `mimlys task cancel <id>`.
- **`running`:** it is working now, in another terminal or in the daemon. Let it finish, or end it with `mimlys task cancel <id>`.
- **`halted`:** mimlys stopped it, for a limit or a rule. `mimlys task show <id>` says why and how to go on; `mimlys task cancel <id>` ends it.

`mimlys task list` shows your tasks and their states. `task cancel` ends a task for good; nothing is written to your project, which only `mimlys promote` does.

## A task is waiting for you

Without a terminal, a task that needs you stops and says:

```text
task <id> is waiting for your approval; run `mimlys task show <id>` then `mimlys approve <id>` or `mimlys reject <id>`
```

Read what it wants with `mimlys task show <id>`, then approve or reject. A question to you is answered with `mimlys answer <id> <text>`.

## The daemon runs another version or configuration

```text
ready: no (the daemon (pid <pid>) that serves this data directory runs another configuration than this file, and would refuse what changes state)
next: run `mimlys daemon restart`: the daemon then reads this version, configuration and secrets, and the tasks it paused are resumed
```

A daemon reads your configuration once, when it starts. After you edit the file or install a new release, restart it ([the daemon](./running-as-a-daemon.md)).

## `demo` and `init` refuse

```text
error (invalid_request): mimlys demo asks you twice: run it in a terminal, or add --yes
```

`demo` asks before the write and before the promotion. Without a terminal it cannot ask: add `--yes`.

```text
there is already a configuration file at <path>, and init never changes a file: run `mimlys check` to see what it holds, edit it yourself, or write a new one elsewhere with `mimlys init --config FILE`
```

`init` never overwrites. Look at the file with `mimlys check`, edit it, or write another with `--config`.

```text
<url> is not on this machine (its host is <host>): init looks only at this machine (localhost, 127.0.0.0/8 or ::1) and never writes an engine elsewhere; for one, see the book: Configuration, "Where a backend is: locality"
```

`init` looks only at your own machine. An engine elsewhere is configured by hand, with the permission the [Configuration](./reference/configuration.md#where-a-backend-is-locality) page describes.

## The daemon's socket path is too long (Linux, macOS)

```text
the daemon's socket path <path> is <n> bytes, past the <limit> this platform allows for a Unix socket; it is never shortened. Use a shorter runtime directory (`XDG_RUNTIME_DIR` on Linux)
```

A Unix socket's path has a small limit. Start from a shorter runtime directory, as the message says.

## `internal`

```text
if nothing on this machine explains it (a full disk, a directory removed while mimlys ran), report it at https://github.com/nabbisen/mimlys/issues with the output of mimlys --version and mimlys status --json
```

An `internal` error ends with these words. Look first at what they name (a full disk, a folder you removed). If nothing explains it, report it with the two outputs: `mimlys --version` and `mimlys status --json`. **Do not include a configuration file's secrets or your project's contents.**

## mimlys ended after a defect of its own

```text
mimlys ended after a defect of its own
```

This line comes second, on standard error (and, for a daemon, in its log `logs/daemon.log`), after a line that says where the panic was; the exit code is 101. It is a defect of mimlys, not of your configuration or your machine: a place that mimlys's own code did not expect, outside the places where it can end one request or one execution and go on. **mimlys ends at once**, because it cannot tell what that place left half done, and your tasks are not lost: a task that was running is `running` in the store until the next `mimlys` command, or `mimlys daemon start`, which finds it and halts it with the reason `recovered`; `mimlys task list` shows it. A daemon removes its socket before it ends, and a command that was talking to it gets `unavailable` with `detail.component: "daemon"`. Report it with the line above and the two outputs that `internal` names; do not include a configuration file's secrets.

A panic inside one daemon request, or inside one execution of a worker, is not this: the request's command gets an error, the execution is a host fault, and the daemon and the task go on.

## If the words are not enough

`mimlys status` shows the whole state; `mimlys events <task>` lists every recorded event of a task; `mimlys task show <task>` shows its plan, grants and what it waits for. Each platform's limits (for example, that on Windows `cargo` cannot run inside the sandbox yet) are in [What mimlys may do to your machine](./what-mimlys-may-do.md).
