# Words used in this book

The words mimlys uses for what it does, in the order a newcomer meets them. The maintainers' [Glossary](./maintainers/glossary.md) is the exact companion of this one: it gives each word its precise meaning for the requirements and the design, and this one is for reading the rest of this part.

**task.** One piece of work you asked for, with a goal in words (`mimlys run "<goal>"`). It has an id, a state, a workspace and a history.

**state.** Where a task is in its life. There are nine: `created` (made, not started), `running`, `waiting_user` (waiting for your approval, your answer or your decision on a plan), `paused` (you paused it), `halted` (mimlys stopped it, for a reason `task show` gives), `recovering` (mimlys is putting its workspace right after a restart), `completed`, `failed` and `cancelled`. The last three are final.

**model.** The language model that decides. mimlys does not include one; you run one, on your machine or, if you allow it in the configuration, on another.

**engine.** The program that serves a model to mimlys: `llama-server` (llama.cpp), Ollama, or another server of the same kind.

**backend.** What `[backends.<name>]` in your configuration names: how mimlys reaches a model (`kind`, `url`, `model`). A task uses the backend named `default`, unless its effort level names another. The **fake backend** is a script of decisions that stands in for a model; the demo uses it.

**probe.** A short, scripted task against your model that tells whether it **acts** on this machine (`mimlys model probe`). It measures what the model did then, not whether it will finish your task. (`mimlys status` also asks each engine whether it answers and lists your model: that is a smaller check, and not this one.)

**decision.** One proposal from the model: a `plan`, an action (`act`), a question to you (`ask_user`), `complete`, or `give_up`. The model proposes; mimlys checks.

**step.** One round: mimlys gives the model what it needs, gets a decision, checks it, runs it, and records the result.

**plan.** The steps the model writes for itself with the `plan` decision, kept as numbered versions. A plan grants nothing. With `--plan-first` you approve the first plan before anything acts.

**question.** What the model asks you with `ask_user`. The task waits (`waiting_user`) for your answer.

**rejection.** mimlys's refusal of a decision before anything runs, with a code and one sentence that tells the model what it may change. Three in a row halt the task, by default.

**observation.** What came of an action, as the model reads it in its next request: bounded and labelled, and data, never instructions.

**action.** What a decision asks to do: read a file, write a file, run a script, call a tool.

**tool.** Something an action can use. **Built-in** tools work on files in the workspace. **External** tools come from a server over the Model Context Protocol (such as rypsok). **Host** tools are commands on your machine that you declare (such as `cargo test`).

**effect.** What an action does to the world, declared once for each tool (`workspace_write`, `host_write`, `external_read`, …). Approval, rollback and recovery follow from it.

**decision transport.** How the model's decision reaches mimlys: as a native function call (`tool_calls`) or as one JSON object written as text (`envelope`). See [Your model](./model.md).

**effort level.** `quick`, `standard` or `deep`: a budget chosen when a task is made. A level is never a permission.

**completion check.** A tool that mimlys runs itself to verify that the goal is reached (`--completion-check`), instead of taking the model's word.

**grant.** Permission to use a tool, a host tool or a network domain. A task holds only the grants it was given; none widens by itself.

**profile.** The rule set a task runs under: its grants, which tools ask your approval, what happens when you reject.

**approval.** Your yes or no to one proposed action: one the profile says to ask about, or one that cannot be undone (an external write, a host write that cannot be reversed). For a plan-first task, it is your yes or no to the plan. mimlys shows it as a **card**, which it writes itself.

**workspace.** A private copy of your project that a task works on. Your project is not touched while a task runs.

**scope.** The directory of your project that a task works on (`--scope`).

**snapshot.** A saved state of a workspace, taken before and after every write. A failed write is rolled back to its snapshot.

**promote.** To bring what a task changed into your project (`mimlys promote <task>`). It shows a **patch**, refuses a **conflict** (a file you changed meanwhile), backs up what it overwrites and asks. It and `rollback --promotion` are the two commands that write to your project; [What mimlys may do to your machine](./what-mimlys-may-do.md) says what else can write.

**rollback.** To restore a workspace to a snapshot, or your project to what it was before a promotion (`mimlys rollback <task> --promotion <id>`, which asks first).

**halt** and **pause.** A halt is a stop by mimlys, for a reason (a limit, a rule, a restart); a pause is a stop by you. You `mimlys task resume` either.

**fork.** A new task started from another task's snapshot, with its grants and a short history of it (`mimlys task new … --from-task <task>`). The source is untouched.

**sandbox.** Where code a task runs is kept: a WebAssembly sandbox with no network, inside a **worker** process that the operating system confines.

**worker.** The program `mimlys-worker`, which runs `run_script`, `run_wasm` and host tools apart from `mimlys` itself. The built-in file tools do not run in it: they run in `mimlys`, through a handle that reaches only the task's copy of the project. It must sit beside `mimlys`; without it those three cannot run, and `status` says why; a task that calls one of them halts (`tool_unavailable`).

**confinement** and **tier.** Confinement is the limits the operating system puts on the worker and on host tools. The tier is what this machine can enforce: `core` (the sandbox only) or `full` (confined host tools too). `mimlys status` shows both.

**runtime.** One running mimlys that drives tasks: an embedded command, or the daemon.

**daemon.** A background process that holds your store and runs every terminal's tasks (`mimlys daemon start`). Optional.

**store.** The database and files of your tasks, in the **data directory**.

**data directory.** Where mimlys keeps everything of its own: the store, workspaces, snapshots, interpreters and logs. [Storage](./reference/storage.md) says what lives where.

**registry.** The few small files, in a directory of their own, by which your runtimes find each other and share the machine. [Storage](./reference/storage.md) says where it is (its `run/` row).

**slot.** One of the `admission_slots` executions (two by default) that all your runtimes together may run at once.

**attestation.** GitHub's record that a downloaded file was built by this repository's workflow from the commit of a signed tag. `gh attestation verify` checks it.

**checksum.** A fingerprint of a file (SHA-256). `SHA256SUMS` lists the one of each archive.
