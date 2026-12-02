# What mimlys may do to your machine

mimlys lets a model act, so the question is fair: what can it touch? This page answers it in plain terms. The short answer: **the model proposes, mimlys decides, and nothing reaches your own files except a promotion you approve.**

## Your files

- **A task works on a copy.** `mimlys run … --scope <dir>` copies the project (without `.git/`, `target/`, `node_modules/`, secrets and the like) into a private workspace under mimlys's data directory. The model's reads and writes happen there.
- **Every write is a transaction:** a snapshot before, a snapshot after, and a rollback when it fails. A failed attempt is undone, not accumulated.
- **Only `mimlys promote <task>` writes to your project.** It shows the difference, refuses if you changed a file in the meantime, backs up what it will overwrite, and asks. `mimlys rollback <task> --promotion <id>` puts the backup back. mimlys never deletes or changes your files in any other way.
- **Nothing leaves the disk except `mimlys task delete`** (and `task prune`), which show what will go and ask.

## What the model can do

- **It can only propose.** Each decision is one structured proposal, checked in order: well formed, a tool you granted, within budgets, and, for anything that writes or reaches out, approved by the rule of its profile. A proposal that fails is sent back to the model with the reason; nothing runs.
- **The approval card is mimlys's own.** It is rendered from the proposal by mimlys, never written by the model, and names every argument, the paths first. `v` shows each argument in full.
- **Tools are built in, or yours.** The built-in file tools work in the workspace. `run_script` runs JavaScript in a WebAssembly sandbox with **no network**, bounded in time, memory and output. External tools over the Model Context Protocol (such as [rypsok](./reference/external-tools.md), for search) and host tools (such as `cargo test`) exist only if you configure them, and a task has them only if you grant them.
- **Grants never widen.** A task holds the grants it was given; none grows by itself, and none exceeds the ceiling your configuration sets.
- **Budgets end a task.** Steps, time and effort are bounded; a task that runs out halts and says why; you may extend it.

## The model's engine

The model runs wherever you start it. By default mimlys talks only to an engine **on this machine** (`localhost`, `127.x.x.x`, `::1`): an engine elsewhere is refused unless you declare `locality = "remote"` and allow it in the policy. What a task's context contains is sent to that engine; for a remote one, that is data leaving your machine, and the configuration asks you to say so first. `mimlys init` looks only at this machine and never downloads a model.

## What mimlys writes

- **Its data directory:** the store, workspaces, snapshots, interpreters, logs. `mimlys status --storage` shows it all.
- **Your configuration file**, only when you run `mimlys init`; never again.
- **Outside the data directory:** the registry of running runtimes (a few tiny files, no task content), and, on Windows, the sandbox's profile and its permissions on folders. [Getting started](./getting-started.md#8-tidying-up) lists them with their paths, and [Uninstalling](./uninstalling.md) says how to remove them.
- **Nothing else:** no installer, no service, no automatic update, no `curl | sh`; mimlys sends nothing anywhere on its own but what you configure (your model engine, the tools you grant) and the one download `init` or `interpreters install` names before it starts. The `demo` makes and removes a folder of its own in the data directory.

## What the confinement is, on each platform

An action that runs code or a host tool runs in a separate worker process that the operating system confines. What it can enforce differs, and `mimlys status` lists, clause by clause, what yours does.

- **Linux:** Landlock for files, seccomp for system calls, and termination of the whole process tree. `cargo test` as a host tool is the demonstration.
- **macOS:** a Seatbelt profile that the worker applies to itself, every mandatory clause enforced; `cargo test` is the demonstration.
- **Windows:** an AppContainer and a Job Object for the worker. The clause suite passes, **but `cargo` itself cannot run inside the container yet**: current Windows refuses an AppContainer the `NUL` device that `cargo`'s child processes open. Host tools that are not `cargo` can run. The container needs read permission on the toolchain folders you declare (`mimlys toolchain grant`), recorded so that `mimlys toolchain revoke --all` removes every one: do that before you uninstall.

Where a platform cannot enforce a clause, `status` says so and mimlys does not pretend: the tier it shows (`full` or less) is true.

## What mimlys does not protect against

mimlys decides what its tools do; it is not a defence against everything on a machine. It does not stop **you** from approving a harmful write, from granting a host tool broad paths, or from pointing a task at a project that holds secrets you do not want a model to read (secrets in a configuration are redacted from what it stores, but a file in your project is a file). It trusts the operating system's own user boundary: another process of your account can reach your data directory, as it can reach your files. The [threat register](./maintainers/threat-register.md) lists what is covered and what is not.

To go on: [How a task runs](./how-a-task-runs.md).
