# Architecture overview

**Status:** a living document: it describes the latest release; what changed when is in the CHANGELOG. First baseline 2026-10-02.
**Informative.**
The normative sources are the [requirements](./requirements.md) and the [external design](./external-design.md); where this page and those disagree, they win.
This page is the entry to the Design part of the book:
what the program is made of, what one step crosses, which page decides what, where each thing is specified, and what to read first.

## 1. Purpose

mimlys sits between an uncertain model and the environment the agent works in.
The model proposes; the runtime decides whether a proposal is well formed, permitted, bounded and recoverable, and only then executes it.

```text
      model                       mimlys runtime                         environment
  "what should     ──decision──▶  valid? granted? bounded? approved?  ──action──▶  workspace,
   I do next?"    ◀─observation─  recoverable? ── execute safely ──  ◀─result──  sandbox, tools
```

## 2. Components

The program is six crates and two executables, `mimlys` and `mimlys-worker`.
Both executables are targets of the `mimlys` crate: the worker's `main` is a call to `mimlys-exec`'s worker entry point, so one install ships both.
The dependency rule points toward the core: the five other crates name `mimlys-core` and no other crate of the workspace, and only `mimlys` names all of them.

| Crate | What it is for | Depends on beyond `mimlys-core` |
|---|---|---|
| `mimlys-core` | Every semantic the external design freezes: states, schemas, validation, effects, grants, approvals, context, recovery logic, events, the step loop, the driver and the handler of the control API; the adapter traits | Nothing that does I/O: no engine, store, HTTP client, MCP SDK or command-line framework (REQ-ARCH-002) |
| `mimlys-persist` | `Persistence` on SQLite: one transaction per transition with its event, integrity rules, recovery at startup; the snapshot files (objects once by content hash, manifests, the journal) | SQLite |
| `mimlys-exec` | The built-in file tools over capability handles; the worker's protocol, entry point and sandbox (Wasmtime); the confinement backends per operating system; host tools; the panic hook; the Win32 calls of the daemon's pipe (foreign calls live in this crate only) | Wasmtime, `cap-std`, the operating system's confinement interfaces |
| `mimlys-model` | `ModelBackend` adapters: OpenAI-compatible HTTP, and the fake backend of tests and replay | An HTTP client |
| `mimlys-mcp` | `ToolProvider` for MCP servers over standard input and output: discovery, import, pinning, calls | The MCP SDK |
| `mimlys` | The command line and the host of the runtime: the commands, configuration, the approval prompt, follow mode, the workspace provider and the composed tools of a task, the registry, the daemon and its client | The other five crates, a command-line parser, and an HTTP client (for `interpreters install`) |

`scripts/check-core-deps.sh` is the guard of the rule's first half: it fails when the core's dependency tree names Wasmtime, SQLite, an HTTP client, an MCP SDK or the command-line parser.
That the other four crates do not depend on each other is a fact of their manifests that no script checks.
No Rust item of any crate is covered by semantic versioning; the program's contract is.

### Processes

- **The runtime process** holds the store's lock, the driver that runs steps, the control API's handler, the model backend, the MCP clients, the registry's entries and the worker's handle.
  It is the process of a command (embedded mode) or the daemon's (served mode); both send the same requests through the same handler (REQ-ARCH-009).
- **A client** is a command that talks to a daemon: it sends requests, follows a task by reading the store (readers take no lock), prompts the user, and sends the stop signals as requests.
  A client never runs a step.
- **The worker** is a child of the runtime process, started at the first execution of a sandbox or a host tool, confined by the operating system where the platform allows.
  One worker at a time serves a runtime's executions (LIM-X2).
  On macOS and Windows the worker belongs to one task, and is replaced at another task's first execution (external design §13).
  The dependency step has a one-shot worker of its own, and `status` and the fitness probe start a probe worker.
  It speaks framed JSON on its standard input and output.
  Its death is an execution failure, never a runtime failure.
  The built-in file tools run in the runtime process, over capability handles.
- **MCP servers** are further children of the runtime process, each with an explicit environment and a session of its own (a Job Object on Windows).
  A server is not confined: it has the user's rights, as any program the user starts does (THR-41).
- **The model service** is separate software the user runs (`llama-server`, Ollama, or any OpenAI-compatible server).

### The registry

The registry is a directory per operating-system user that every runtime of the user shares, outside every confinement's write set.
It is `$XDG_RUNTIME_DIR/mimlys` on Linux when that variable names an existing absolute directory; otherwise `mimlys/run` under the platform's default data directory.
It holds one entry for each execution slot taken (LIM-X5), each engine gate held (LIM-O12) and each runtime that waits for either, and, for a daemon, a record of its own kind (not an entry, so that an older release leaves it alone).
An entry is a locked empty file and a text file; a free lock is a dead holder, so a stale entry is exact to find.
The registry is a liveness aid: a runtime that cannot use it goes on without admission and says why.
`mimlys/src/registry.rs` is the code; [Storage](../reference/storage.md#the-registry) is the page for users.

### The transport

A daemon serves one operating-system user and one data directory.
Its transport is a Unix socket in the registry's directory (`d-<hash>.sock`, mode 0600) on Linux and macOS, and a named pipe whose DACL admits the user alone on Windows.
Both ends check the other's user before a word is said.
A connection opens with two hellos and an answer whose shapes never change; the requests after them are the runtime's own and are never exchanged between versions, except `stop`, which is fixed for every version, so that any release can stop any release's daemon.
Each request has its own connection (a follower's subscription is one more), so that a stop signal is never held behind a request that waits for a step.
The code is `crates/mimlys/src/daemon/`; the rules are external design §19.5, and [Running mimlys as a daemon](../running-as-a-daemon.md) is the page for users.

## 3. One step

A step takes a task from a decision to an observation.
The driver (core) hands the task to `run_step`, and the step crosses these components in order:

```text
assemble context ─▶ backend.generate ─▶ parse strictly ─▶ validate (12 stages)
      ▲                                                        │
      │                                   rejected ◀───────────┼──────────▶ authorized
      │                                       │                                 │
      │                                   feedback                      approval needed? ─▶ waiting_user
      │                                                                         │
      │                                                                 snapshot_before (write effects)
      │                                                                         │
      │                                                            slot taken, then execute (tool provider)
      │                                                                         │
      └──────────── observation ◀── normalize ◀── execution record ◀── rollback on failure (write effects)
```

- **Assemble** (core `context`): the segments of the prompt, from the task's record in the store, with provenance marked in the structure.
- **Generate** (`mimlys-model`): one request to the model service; `mimlys` chooses the backend by its name.
- **Parse and validate** (core): the strict parser, then the twelve stages of external design §6.3; no path that an argument names is touched before the last (the quota's measure of the workspace is taken before stage 1 and reads no argument).
- **Approval** (core renders the card, the client's prompt shows it): the task waits as `waiting_user`; the answer returns as a request.
- **Snapshot** (`mimlys` workspace provider over `mimlys-persist`'s snapshot files): before a write effect.
- **Slot** (`mimlys` registry): taken before the action is recorded `running`, returned when the execution ends.
- **Execute** (`ToolProvider::execute`, one provider per kind): built-in file tools in the runtime process; `run_script`, `run_wasm` and host tools in the worker; MCP tools through `mimlys-mcp`.
- **Observe** (core): the record is normalized and bounded, a failed write is restored from its snapshot, and the observation becomes part of the next context.

Every arrow that changes state is a durable transaction before the next one starts (external design §16.2).
Steps of one task never overlap, and a client never runs one.

**What a crash leaves.**
At a start that can write, each task found `running` is recovered first.
Then the promotions, the deletion journals and the snapshot journals that a crash left are finished or undone, and the blob files that no record names are removed.
Last, the store is checked: the check reads the snapshot rows that the journals repair, and a restore verifies its backup's manifest and every object's hash before it changes anything.
A task's action in flight is marked `unknown`, then disposed of by effect: a workspace write is restored from its snapshot, and a read can run again, and the task halts as `recovered`; an external write, a host write or an external read that is not repeatable halts it as `unknown_outcome` with the action listed.
Nothing is re-executed.
A daemon's start can return a cleanly recovered task to `running` when `[policy.recovery] auto_resume` is on; a command's start cannot (external design §16.3).

## 4. Security layers

```text
user authority ─ control API session ─ policy ceiling ─ grants ─ schema ─ authorization before existence
 ─ effects and approvals ─ budgets ─ worker process ─ OS confinement ─ WASI sandbox ─ triple guard ─ audit
```

Each layer assumes the others may fail.
The approval card is rendered by the runtime, never by the model; only two commands write into the user's tree, `promote` and `rollback --promotion`, and each asks first.
The order of evaluation is external design §21.1.

## 5. Which page decides

1. **The [requirements](./requirements.md)** decide what shall hold: every requirement has an identifier, a verification method and a place in the tests.
2. **The [external design](./external-design.md)** decides how it is met wherever it can be seen from outside: states, schemas, rejections, the control API, the daemon, the files.
   Its section numbers do not change.
3. **The registers** hold what the two cite by identifier:
   the [limits register](./limits-and-defaults.md) holds every number (`LIM-`), and the [threat register](./threat-register.md) holds every threat and its controls (`THR-`).
   Its [reviews](./threat-reviews.md) are a record.
4. **This page, the [glossary](./glossary.md) and the [repository guards](./repository-guards.md)** inform and decide nothing.
   Where they disagree with the pages above, those win.
5. **The reference** ([command line](../reference/cli.md), [configuration](../reference/configuration.md), [the contract](./contract.md)) and the pages for users are a reader's copy: they say what the program does for someone who uses it.
   When one disagrees with the design, one of the two is wrong; read the code, and correct the page that is.

The [reports](./reports.md) and [Baseline and milestones](./milestones.md) are records of measurements and of how the requirements were first met; they decide nothing.

## 6. Where each thing is specified

**A crate** is specified by the sections below, and implemented in the modules named.

| Crate | External design | Requirements | Where its code starts |
|---|---|---|---|
| `mimlys-core` | [§4 Control API](./external-design.md#4-control-api), §5 task states, [§6 steps and decisions](./external-design.md#6-steps-and-decisions), [§7 actions](./external-design.md#7-actions), §8 observations, [§9 capabilities and policy](./external-design.md#9-capabilities-and-policy), [§10 approvals](./external-design.md#10-approvals-and-questions), §15 context, [§17 events](./external-design.md#17-events-metrics-and-logs), [§18 errors](./external-design.md#18-errors-of-the-control-api), [§20 failure](./external-design.md#20-failure-and-degradation) | [§5 to §9](./requirements.md#5-task-lifecycle), §13 | `runtime/`, `driver.rs`, `validate.rs`, `spi.rs` |
| `mimlys-persist` | [§16 persistence and recovery](./external-design.md#16-persistence-and-recovery), §14.3 snapshots | [§14](./requirements.md#14-persistence-and-recovery) | `store.rs`, `snapshots.rs`, `recovery.rs` |
| `mimlys-exec` | §11 built-in tools, §12 sandbox, [§13 worker and confinement](./external-design.md#13-worker-and-confinement) | [§10](./requirements.md#10-sandbox), [§11](./requirements.md#11-worker-and-confinement) | `worker.rs`, `worker_main.rs`, `sandbox.rs`, `confine/`, `host_tool.rs` |
| `mimlys-model` | §15.4 the `tool_calls` transport, [§19](./external-design.md#19-operator-interface) for the backends' configuration | [§19](./requirements.md#19-model-backend) | `openai.rs`, `fake.rs` |
| `mimlys-mcp` | §11.1 external tools | [§20](./requirements.md#20-mcp-client) | `tools.rs`, `client.rs`, `import.rs` |
| `mimlys` | [§14 workspace](./external-design.md#14-workspace), §19.1 to §19.2 configuration and commands, §19.3 the registry, §19.5 the daemon | [§12](./requirements.md#12-workspace), [§15](./requirements.md#15-scheduling-and-concurrency), [§21](./requirements.md#21-operator-interface-configuration-and-cli) | `main.rs`, `app.rs`, `commands/`, `workspace.rs`, `registry.rs`, `daemon/` |

**A requirement** is found by its prefix; its section of the requirements and its sections of the external design are in the table below.
The external design's section 24 lists every identifier with the sections that carry it.

| Prefix | Requirements | External design |
|---|---|---|
| `REQ-ARCH` | [§4 Architecture](./requirements.md#4-architecture) | §3, §13.1 |
| `REQ-TASK` | [§5 Task lifecycle](./requirements.md#5-task-lifecycle) | §4, §5 |
| `REQ-DEC` | [§6 Control loop and decisions](./requirements.md#6-control-loop-and-decisions) | §6 |
| `REQ-CAP` | [§7 Capabilities and policy](./requirements.md#7-capabilities-and-policy) | §9 |
| `REQ-APR` | [§8 Approvals and questions](./requirements.md#8-approvals-and-questions) | §10 |
| `REQ-TOOL` | [§9 Tools and effects](./requirements.md#9-tools-and-effects) | §7, §11 |
| `REQ-SBX` | [§10 Sandbox](./requirements.md#10-sandbox) | §12 |
| `REQ-CONF` | [§11 Worker and confinement](./requirements.md#11-worker-and-confinement) | §13 |
| `REQ-WS` | [§12 Workspace](./requirements.md#12-workspace) | §14 |
| `REQ-CTX` | [§13 Context and observations](./requirements.md#13-context-and-observations) | §8, §15 |
| `REQ-PERS` | [§14 Persistence and recovery](./requirements.md#14-persistence-and-recovery) | §16 |
| `REQ-SCHED` | [§15 Scheduling and concurrency](./requirements.md#15-scheduling-and-concurrency) | §4, §19.3, §19.5 |
| `REQ-OBS` | [§16 Observability and audit](./requirements.md#16-observability-and-audit) | §17 |
| `REQ-SEC` | [§17 Security](./requirements.md#17-security) | §21, §20 |
| `REQ-PRIV` | [§18 Privacy and secrets](./requirements.md#18-privacy-and-secrets) | §14.2, §17.3 |
| `REQ-MDL` | [§19 Model backend](./requirements.md#19-model-backend) | §15.4, §19.1 |
| `REQ-MCP` | [§20 MCP client](./requirements.md#20-mcp-client) | §11.1 |
| `REQ-CFG`, `REQ-CLI` | [§21 Operator interface](./requirements.md#21-operator-interface-configuration-and-cli) | §19 |
| `REQ-PLAT`, `REQ-ENG` | [§22 Platforms and engineering](./requirements.md#22-platforms-and-engineering) | §13.3, §22; [Landing and releasing](./releasing.md) |
| `REQ-TEST` | [§23 Testing](./requirements.md#23-testing) | [Repository guards](./repository-guards.md) |
| `REQ-MAIN` | [§24 Maintainability and versioning](./requirements.md#24-maintainability-and-versioning) | §22.6; [the contract](./contract.md) |

**A guard** is a script or a job of the repository; [Repository guards](./repository-guards.md) has one section for each, and [Landing and releasing](./releasing.md) has the jobs that serve a release.

| Guard | Holds |
|---|---|
| `scripts/check-core-deps.sh` | REQ-ARCH-002: the core's dependencies |
| `scripts/check-unsafe.sh` | REQ-ENG-001: unsafe code only where a requirement allows it |
| `scripts/check-req-tests.sh` | REQ-TEST-001, REQ-SEC-004: every invariant is named by a test |
| `scripts/check-skip-tier.sh` | REQ-PLAT-003: no Linux test skips on the tier |
| `scripts/check-license-files.sh` | Each crate carries the root's `LICENSE` and `NOTICE`, byte for byte |
| `scripts/check-panic-rule.sh`, `scripts/check-hidden.sh` | The panic rule's rules of code (external design §20.1); every public item at a crate's root is hidden from the documentation |
| `scripts/check-doc-refs.sh`, `scripts/check-doc-rules.sh`, `scripts/check-rfcs.sh` | The book's references and rules; the RFC folders |
| The hostile corpus, the Verus proof | REQ-SEC-013 and REQ-TEST-017; REQ-TEST-018 |
| The `check`, `rules`, `msrv`, `deny` and `package` jobs | REQ-TEST-014 and REQ-PLAT-001: the gate |
| The book, tested-block, sign-off and model jobs | REQ-ENG-007 to REQ-ENG-010: [Landing and releasing](./releasing.md) |

## 7. A reading order

1. This page, then the [glossary](./glossary.md): the words, and what runs where.
2. The requirements, [§0 to §4](./requirements.md#0-how-to-read-this-document): how to read them, the principles P1 to P10, the actors and the trust boundaries.
3. The external design, [§1](./external-design.md#1-system-context) to [§9](./external-design.md#9-capabilities-and-policy): the actors, the control API, a task's states, steps and actions, observations, and grants.
4. [§13](./external-design.md#13-worker-and-confinement), [§14](./external-design.md#14-workspace) and [§16](./external-design.md#16-persistence-and-recovery): the worker, the workspace and what a crash leaves; then [§19.5](./external-design.md#19-operator-interface), the daemon.
5. The [limits register](./limits-and-defaults.md): every number, its range and its basis.
   The [threat register](./threat-register.md): what the controls answer.
6. [Repository guards](./repository-guards.md), then [Landing and releasing](./releasing.md), and `CONTRIBUTING.md` at the repository root: how a change lands.
7. [How a task runs](../how-a-task-runs.md) and [Decisions, tools and observations](../reference/decisions-and-tools.md), for the picture a user has; the [reports](./reports.md) last.

## 8. What stays true

The anchors of the design are the principles of the requirements' [§2](./requirements.md#2-principles): the runtime is the authority, model output is untrusted, grants never widen, every bound comes from one register, every transition is durable, and an unknown outcome is a state.
They outlive any technology choice: backends, engines, storage and transports are adapters.
What is not built is named in [§25 Deferred requirements](./requirements.md#25-deferred-requirements).
