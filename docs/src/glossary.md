# Words used in this book

The words mimlys uses for what it does, in the order a newcomer meets them. (The maintainers' [Glossary](./maintainers/glossary.md) is the exact one; this one is for reading the rest of this part.)

**task.** One piece of work you asked for, with a goal in words (`mimlys run "<goal>"`). It has an id, a state (`created`, `running`, `waiting_user`, `paused`, `halted`, `completed`, `failed`, `cancelled`), a workspace and a history.

**model.** The language model that decides. mimlys does not include one; you run one on your machine.

**engine.** The program that serves a model to mimlys: `llama-server` (llama.cpp) or Ollama.

**backend.** What `[backends.<name>]` in your configuration names: how mimlys reaches a model (`kind`, `url`, `model`). The `default` backend is the one tasks use. The **fake backend** is a script of decisions that stands in for a model; the demo uses it.

**probe.** A short, scripted task against your model that tells whether it **acts** on this machine (`mimlys model probe`). It measures what the model did then, not whether it will finish your task.

**decision.** One proposal from the model: a `plan`, an action (`act`), a question to you (`ask_user`), `complete`, or `give_up`. The model proposes; mimlys checks.

**step.** One round: mimlys gives the model what it needs, gets a decision, checks it, runs it, and records the result.

**action.** What a decision asks to do: read a file, write a file, run a script, call a tool.

**tool.** Something an action can use. **Built-in** tools work on files in the workspace. **External** tools come from a server over the Model Context Protocol (such as rypsok). **Host** tools are commands on your machine that you declare (such as `cargo test`).

**effect.** What an action does to the world, declared once for each tool (`workspace_write`, `host_write`, `external_read`, …). Approval, rollback and recovery follow from it.

**grant.** Permission to use a tool, a host tool or a network domain. A task holds only the grants it was given; none widens by itself.

**profile.** The rule set a task runs under: its grants, which tools ask your approval, what happens when you reject.

**approval.** Your yes or no to a proposed action that the profile says to ask about. mimlys shows it as a **card**, which it writes itself.

**workspace.** A private copy of your project that a task works on. Your project is not touched while a task runs.

**scope.** The directory of your project that a task works on (`--scope`).

**snapshot.** A saved state of a workspace, taken before and after every write. A failed write is rolled back to its snapshot.

**promote.** To bring what a task changed into your project (`mimlys promote <task>`). The only way anything reaches your files. It shows a **patch**, refuses a **conflict** (a file you changed meanwhile), backs up what it overwrites and asks.

**rollback.** To restore a workspace to a snapshot, or your project to what it was before a promotion (`mimlys rollback <task> --promotion <id>`).

**sandbox.** Where code a task runs is kept: a WebAssembly sandbox with no network, inside a **worker** process that the operating system confines.

**worker.** The program `mimlys-worker`, which runs a task's actions apart from `mimlys` itself. It must sit beside `mimlys`.

**runtime.** One running mimlys that drives tasks: an embedded command, or the daemon.

**daemon.** A background process that holds your store and runs every terminal's tasks (`mimlys daemon start`). Optional.

**store.** The database and files of your tasks, in the **data directory**.

**data directory.** Where mimlys keeps everything of its own: the store, workspaces, snapshots, interpreters and logs.

**registry.** The few tiny files, outside the data directory, by which your runtimes find each other and share the machine.

**slot.** One of the `admission_slots` executions (two by default) that all your runtimes together may run at once.

**attestation.** GitHub's record that a downloaded file was built by this repository's workflow from the commit of a signed tag. `gh attestation verify` checks it.

**checksum.** A fingerprint of a file (SHA-256). `SHA256SUMS` lists the one of each archive.
