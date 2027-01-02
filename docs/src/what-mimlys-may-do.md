# What mimlys may do to your machine

mimlys lets a model act, so the question is fair: what can it touch? This page answers it in plain terms. The short answer: **the model proposes, mimlys decides, and your own files change only through a promotion you approve, or the reversal of one.** That holds for everything the model does through mimlys's own tools and sandbox. A tool server you declare is a program of yours and runs with your rights: [Tool servers run with your rights](#tool-servers-run-with-your-rights).

## Your files

- **A task works on a copy.** `mimlys run … --scope <dir>` copies the project (without `.git/`, `target/`, `node_modules/`, secrets and the like) into a private workspace under mimlys's data directory. The model's reads and writes happen there.
- **Every write is a transaction:** a snapshot before, a snapshot after, and a rollback when it fails. A failed attempt is undone, not accumulated.
- **Nothing is deleted unless you ask.** `mimlys task delete` and `mimlys task prune` show what will go and ask. Nothing expires.

### What writes to your project

Two commands write to your project, and each asks first:

| Command | What it writes |
|---|---|
| `mimlys promote <task>` | The task's changes. It shows the difference, refuses if you changed a file in the meantime, backs up what it will overwrite, and asks. |
| `mimlys rollback <task> --promotion <id>` | What that promotion replaced, from its backup. It asks, and refuses a path you edited since, unless you add `--overwrite-edited`. |

A host tool you declared writes only inside its own task's private workspace and temporary directory, never in your project. The grants `host_read` and `host_write` are reserved: `mimlys grant` refuses them. mimlys changes your files in no other way.

`--yes` answers either question for you; without a terminal, it is the only way to answer. [How a task runs](./how-a-task-runs.md) walks through a promotion.

## What the model can do

- **It can only propose.** Each decision is one structured proposal, checked in order: well formed, a tool you granted, within budgets, and, for anything that writes or reaches out, approved by the rule of its profile. A proposal that fails is sent back to the model with the reason; nothing runs.
- **The approval card is mimlys's own.** It is rendered from the proposal by mimlys, never written by the model, and names every argument, the paths first. `v` shows each argument in full.
- **Tools are built in, or yours.** The built-in file tools work in the workspace. `run_script` runs JavaScript in a WebAssembly sandbox with **no network**, bounded in time, memory and output. External tools over the Model Context Protocol (such as [rypsok](./reference/external-tools.md), for search) and host tools (such as `cargo test`) exist only if you configure them, and a task has them only if you grant them. A host tool runs confined; a tool server does not (see [Tool servers run with your rights](#tool-servers-run-with-your-rights)).
- **Grants never widen.** A task holds the grants it was given; none grows by itself, and none exceeds the ceiling your configuration sets.
- **Budgets end a task.** Steps, time and effort are bounded; a task that runs out halts and says why; you may extend it.

## The model's engine

The model runs wherever you start it. By default mimlys talks only to an engine **on this machine** (`localhost`, `127.x.x.x`, `::1`). A task is refused an engine elsewhere unless all three hold:

- the backend declares `locality = "remote"`;
- the policy allows it: `policy.remote_backend_allowed = true`;
- the task's profile has `external = true`. None of the shipped profiles has.

[Configuration](./reference/configuration.md) has the rules. With the first two set, `mimlys status` still asks that engine whether it answers: its model list and a one-word request, never your task's content. What a task's context contains is sent to that engine; for a remote one, that is data leaving your machine, and the configuration asks you to say so first. `mimlys init` looks only at this machine and never downloads a model.

## What mimlys writes

- **Its data directory:** the store, workspaces, snapshots, interpreters, logs. [Storage](./reference/storage.md) lists what lives where; `mimlys status --storage` shows what is stored.
- **Your configuration file**, only when you run `mimlys init`, which never overwrites a file.
- **The registry of running runtimes:** a few small files, no task content. [Storage](./reference/storage.md) says where it is (its `run/` row).
- **On Windows, the sandbox's profile and its permissions on folders.** [Uninstalling](./uninstalling.md) says how to remove them.
- **On macOS with an Xcode selected,** mimlys runs `xcrun --find` for a fixed list of build tools, so that the system's own `xcrun` cache exists in your temporary directory. That file belongs to the system and is shared with every developer tool ([Host tools](./reference/host-tools.md#nothing-to-do-for-xcrun)).
- **Nothing else:** no installer, no service, no automatic update, no `curl | sh`. mimlys sends nothing anywhere on its own but what you configure (your model engine, the tools you grant) and the one download `init` or `interpreters install` names before it starts. The `demo` makes a folder of its own in the data directory, and removes it when it ends (`--keep` keeps it).

## What the confinement is, on each platform

An action that runs code or a host tool runs in a separate worker process that the operating system confines. What it can enforce differs, and `mimlys status` lists, clause by clause, what yours does.

- **Linux:** Landlock for files, seccomp for system calls, and termination of the whole process tree. `cargo test` as a host tool is the demonstration.
- **macOS:** a Seatbelt profile that the worker applies to itself, every mandatory clause enforced; `cargo test` is the demonstration.
- **Windows:** an AppContainer and a Job Object for the worker. The clause suite passes, **but `cargo` itself cannot run inside the container**: Windows refuses an AppContainer the `NUL` device that `cargo`'s child processes open. Host tools that are not `cargo` can run. The container needs read permission on the toolchain folders you declare (`mimlys toolchain grant`), recorded so that `mimlys toolchain revoke --all` removes every one: do that before you uninstall.

Where a platform cannot enforce a clause, `status` says so and mimlys does not pretend: the tier it shows (`full` or `core`) is true. [Host tools](./reference/host-tools.md) has each platform's confinement and the Windows limit in full.

## Tool servers run with your rights

A tool server that you declare under `[servers.<name>]` (rypsok, for search) is a program of yours. mimlys starts it as a child process and does not confine it: it reads, writes and sends with your rights, as any program you start yourself does. Everything above about the confinement is about the worker, which runs `run_script`, `run_wasm` and host tools; a server is not one of them.

What mimlys does for a server:

- It starts it with an empty environment: only the variables you name in `env_allow` and `env_secrets` reach it. The server leads a session of its own (a Job Object on Windows), so that ending it ends what it started, and its working directory is mimlys's data directory.
- It shows the model only the tools you granted, with the definitions pinned when the task was made.
- It takes each tool's effect from your declaration, never from the server's own claim. Every call of a tool declared `external_write` asks you first, and a destination that a tool's `destination_arguments` names is refused, before the call is sent, unless a `network` grant covers it.

What mimlys does not do: limit what the server process itself reads, writes or sends. A `web_search` query, which is the model's own text, leaves the machine through the server without a `network` grant. To narrow what a server may do, use the means the server's own guide gives: for rypsok, its deployment guide at [github.com/nabbisen/rypsok](https://github.com/nabbisen/rypsok). [External tools: rypsok](./reference/external-tools.md#how-mimlys-runs-the-server) shows how mimlys runs it.

## What mimlys does not protect against

mimlys decides what its tools do; it is not a defence against everything on a machine. It does not stop **you** from approving a harmful write, from granting a host tool broad paths, or from pointing a task at a project that holds secrets you do not want a model to read (secrets in a configuration are redacted from what it stores, but a file in your project is a file). It trusts the operating system's own user boundary: another process of your account can reach your data directory, as it can reach your files. The [threat register](./maintainers/threat-register.md) lists what is covered and what is not.

To go on: [How a task runs](./how-a-task-runs.md).
