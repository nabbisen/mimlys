# mimlys — Requirements Specification

**Status:** a living document: it describes the latest release; what changed when is in the CHANGELOG. First baseline 2026-10-02.
**Normative.**
Precedence: the project's constraints and rules, then this document, then the [external design](./external-design.md), then the [architecture overview](./architecture.md) (informative).

## 0. How to read this document

Every requirement has an identifier and a verification method:

| Code | Verification |
|---|---|
| T | Automated test in CI |
| I | Inspection of code, configuration or documents by the reviewer |
| A | Analysis: a threat-model review or a measurement report |
| D | Demonstration against a live backend, tool server or platform |

A limit is never written here as a number; it is cited as a `LIM-` identifier of [Limits and Defaults](./limits-and-defaults.md).
A figure that is not a limit (a file mode, a minimum version, a count of items) is written where a requirement needs it.
Threats are cited as `THR-` identifiers of the [Threat Register](./threat-register.md).
Terms are those of the [Glossary](./glossary.md).
A requirement that an RFC decided may cite it, as a link, for the reason.

Normative words: **shall** (binding), **should** (binding unless a recorded reason exists), **may** (permitted).

Every identifier of the draft requirements specification of the startup phase is accounted for in [Baseline and milestones](./milestones.md#disposition-of-the-draft-requirements).

### The features that cut across sections

The sections follow the subsystems.
A feature that reaches several of them is listed here, with every requirement that carries a part of it.

| Feature | What it is | Requirements |
|---|---|---|
| The daemon | A runtime served to every client of the user, with one owner of the store, one scheduler and a private transport | REQ-ARCH-009, REQ-PERS-014, REQ-SCHED-008, REQ-SEC-016, REQ-CLI-008; the task's wait in line: REQ-SCHED-001; its waits as metrics: REQ-OBS-009; recovery driven at its start: REQ-PERS-007; its Windows transport module: REQ-CONF-010 |
| Effort levels and several backends | A task's level, its envelope and its backend, the plan gate, the fitness probe, and what each step and task records | REQ-TASK-013, REQ-TASK-015, REQ-CFG-007, REQ-MDL-010, REQ-MDL-011, REQ-PERS-015, REQ-OBS-010 |
| The first hour | Readiness, the demonstration, the first configuration and the messages that lead a person through them | REQ-CLI-010, REQ-CLI-011, REQ-CLI-012, CLR-13 (§2.1), REQ-MDL-011, REQ-CFG-002, REQ-CFG-006 |
| Several tasks on one machine | Limits per runtime and per user, the engine gate, the project scope, and the pages that show the machine's state | REQ-SCHED-001, REQ-SCHED-006, REQ-SCHED-007, REQ-SCHED-008, REQ-TASK-012, REQ-WS-013, REQ-WS-014, REQ-OBS-009, REQ-PERS-013, REQ-CLI-007 |
| The contract | What a release promises and how the versions of its parts are kept | REQ-MAIN-001, REQ-MAIN-002, REQ-MAIN-005, REQ-MAIN-006, REQ-ARCH-004, REQ-DEC-002, REQ-PERS-002, REQ-PERS-012, REQ-CLI-004, REQ-CAP-010 |
| The release and the book | How a release is built, signed and published, how the book is published and tested, and the gate every change passes | REQ-PLAT-001, REQ-PLAT-002, REQ-ARCH-007, REQ-ENG-006, REQ-ENG-007, REQ-ENG-008, REQ-ENG-009, REQ-ENG-010, REQ-TEST-014, REQ-TEST-018 |

---

## 1. Purpose and scope

mimlys is a local AI-agent execution and safety runtime.
It accepts a goal from a user, lets a model propose one decision at a time, validates each decision against a fixed schema, the task's grants and its budgets, executes the resulting action inside explicit boundaries, records what happened, and lets the user see and control every step.
It runs on the user's machine; the model is a replaceable backend; tools are built in, served over MCP, or declared host tools.

In scope: task lifecycle and budgets;
the decision schema and validation;
capability grants and the policy ceiling;
approvals and questions;
built-in tools;
the WASM sandbox;
the execution worker and its confinement;
workspaces, snapshots, rollback and promotion;
context assembly;
persistence and recovery;
events, metrics and audit;
the model-backend and MCP-client adapters;
the CLI and configuration.

Out of scope, as non-goals: implementing or training a model;
a search engine or browser (rypsok is a separate project and an external tool);
a GUI, TUI or web UI;
a general operating-system sandbox beyond the use of existing mechanisms;
an opinionated agent framework;
multi-user or remote operation (deferred, §25);
a built-in network adapter;
model-based summarization inside the core.

---

## 2. Principles

| # | Principle |
|---|---|
| P1 | **The runtime is the authority.** Model output is a proposal. Grants, budgets, policy and approvals change only through the user's or administrator's channel |
| P2 | **Default deny.** No grant, no operation; no network unless a tool is granted it; nothing touches the user's tree except `promote` and `rollback --promotion`, each confirmed by the user |
| P3 | **Freeze semantics, replace technology.** States, schemas, effects, validation order and recovery semantics are fixed by this specification; backends, sandbox engine, storage and transports are adapters |
| P4 | **Fail closed.** An error in validation, policy, confinement or persistence means no execution, never execution with less protection |
| P5 | **Bounded everything.** Every step, execution, request, output and context has a limit from the limits register |
| P6 | **Recoverable by construction.** Every transition is durable; every write action has a snapshot before it; an unknown outcome is a state, not a guess |
| P7 | **Data is never an instruction.** Observations, tool definitions and user answers carry provenance into the prompt and never merge with instructions |
| P8 | **One name, one meaning** (glossary); numbers in one place (limits register); threats in one place (threat register) |
| P9 | **Users are never confused.** Interface clarity rules §2.1 apply to the model-facing schema, the control API, the CLI and the configuration |
| P10 | **Honest scope.** What a platform cannot make safe is declared unavailable, with the reason, not weakened |

### 2.1 Interface clarity rules

| # | Rule |
|---|---|
| CLR-1 | A tool or command does what was asked, or it refuses and says why. It never does something else silently |
| CLR-2 | No silent fallback: an invalid value is an error that lists the valid ones; model output is never repaired |
| CLR-3 | No silent reduction: a value above a ceiling is an error that states the ceiling |
| CLR-4 | Every decision, action, task and request ends in exactly one outcome from a small, fixed vocabulary |
| CLR-5 | Every rejection and error says what the caller may change |
| CLR-6 | One name for each thing, one meaning for each name; one casing rule: snake_case fields, lowercase enum values |
| CLR-7 | A name says what is counted: `max_chars`, `deadline_ms`, `memory_mib` |
| CLR-8 | Few tools, few parameters, flat schemas, enumerations instead of free text |
| CLR-9 | Defaults are safe, come from the limits register, and are the same everywhere |
| CLR-10 | External text is marked in the structure, never inside a string, and never written by the runtime into an instruction |
| CLR-11 | What the runtime changes in external text, it reports through a notice |
| CLR-12 | Clarity is measured: rejections are counted per code, and a rising count is a defect of the interface |
| CLR-13 | A message to a person speaks plainly first: where the person can change something it names the setting (`admission_slots`), not a register id; an id (`LIM-…`, `RFC …`) comes only after the words, if at all; it names the path or URL it concerns, and gives one next step. Its error kind is true: `internal` only for a defect of mimlys or a failure of the machine it did not expect, whose next step is to report it ([RFC 018](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/018-the-first-hour.md)) |

---

## 3. Actors and trust boundaries

| Actor | Trust |
|---|---|
| User | Authority for goals, approvals, answers and grants within the ceiling |
| Administrator | Authority for the ceiling, backends, tool servers and host tools, through configuration |
| Client | Trusted to relay the user's requests; never a policy authority |
| Model and backend | Untrusted output; the backend's locality is a policy attribute |
| Built-in tools | Trusted code operating only through capability handles |
| External tool servers (MCP) | Untrusted content and definitions; effects declared by the administrator |
| Host tools | Untrusted executions confined by the operating system |
| Sandbox and worker | Trusted enforcement components, treated as one layer among several |
| Persistence store and snapshots | Trusted after integrity checks |
| Operating system | Boundary outside mimlys |

Boundaries, cited as `B1` to `B9`:

| ID | Boundary | Crossed by |
|---|---|---|
| B1 | Client → runtime | Control-API requests: goals, approvals, answers, grants |
| B2 | Runtime → backend | Prompts; back: model text |
| B3 | Runtime → built-in tools | Authorized actions; back: results |
| B4 | Runtime → worker | Execution requests; back: execution records |
| B5 | Worker → operating system | Sandbox and confined processes |
| B6 | Runtime → MCP servers | Tool calls; back: results and definitions |
| B7 | Runtime → persistence | Transitions, events, blobs, snapshots |
| B8 | Runtime → project scope | Materialization in; `promote` and `rollback --promotion` out |
| B9 | Administrator → runtime | Configuration and secrets by reference |

---

## 4. Architecture

### REQ-ARCH-001 Layer separation · I
The workspace shall consist of the crates `mimlys-core` (domain model, state machines, decision schema, validation, grants and policy, effects, context assembly, recovery logic), `mimlys-persist` (SQLite store and snapshot store), `mimlys-exec` (built-in tools over capability handles, worker protocol, sandbox, confinement backends, host tools), `mimlys-model` (backend adapters), `mimlys-mcp` (MCP client adapter) and `mimlys` (CLI and runtime host).
Dependencies point toward the core; the core depends on none of the others.

### REQ-ARCH-002 Core without I/O or protocol dependencies · T
`mimlys-core` shall not depend on Wasmtime, SQLite, an HTTP client, an MCP SDK or a CLI framework.
CI shall fail when such a dependency appears (REQ-TEST-014).
Tokio is permitted.

### REQ-ARCH-003 Asynchronous runtime · I
Tokio is the executor.
No abstraction over the executor shall exist for the sake of replaceability.

### REQ-ARCH-004 Three API tiers · I
The runtime shall have exactly three interfaces: the *control API* for clients (tasks, approvals, answers, grants, events, status), the *adapter SPI* (`ModelBackend` with `BackendDirectory`, `ToolProvider`, `WorkspaceProvider` with its reading half `WorkspaceRead`, `Persistence` with its reading half `PersistenceRead`, and `Admission`; execution is `ToolProvider::execute`, and the approval prompt is the host's `Interaction`), and the *loop API* (`run_step`, `run_until_wait`).
The control API shall contain no operation that submits a decision, validates an action or executes anything directly.
It is a set of serializable requests and responses through one handler, and every client, the embedded CLI included, uses it;
every state-changing request carries a request id recorded with its change, and a repeated id returns the recorded outcome.
The three are the architecture's boundaries.
None is a Rust interface that semantic versioning covers (REQ-MAIN-001); covering one would be an addition, which comes in a minor release (external design §22.6).
([RFC 014](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/014-local-daemon.md); [RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md))

### REQ-ARCH-005 Runtime authority by construction · T
The executor interface shall accept only authorized-action values that the validation pipeline alone can construct, so that no code path, including built-in tools, promotion and recovery, can execute without passing validation.
(INV-01)

### REQ-ARCH-006 Deterministic control logic · T
Given the same persisted inputs, the same backend outputs (fake backend) and the same tool results, with an injected clock and identifier source, the runtime shall produce the same sequence of transitions and events.
(REQ-TEST-016)

### REQ-ARCH-007 Pinned engines · I
Wasmtime and the MCP SDK shall be pinned to exact versions and updated only through a reviewed change that names the advisories fixed and the features gained.
Wasmtime is pinned on a long-term-support line, so that every release of mimlys keeps an engine that receives security fixes; the pin moves to the next such line within that line's first year ([RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md)).

### REQ-ARCH-008 Worker process · T
Every sandbox execution and every host-tool execution shall happen in the worker process, never in the runtime process.
The worker's death shall be an execution failure, never a runtime failure.

### REQ-ARCH-009 Two deployment modes · T
The runtime shall run embedded in the client or served by a daemon of the user; every rejection code, event, state, `--json` field and message means the same in both, and `status` says which mode is in force.
([RFC 014](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/014-local-daemon.md))

---

## 5. Task lifecycle

### REQ-TASK-001 Creation · T
`create_task` shall accept a goal of 1 to LIM-D4 characters, a project scope (an existing directory outside the runtime data directory, with optional include patterns), a profile (default from configuration), optional grants within the ceiling, optional budgets within the ceiling, and an optional completion check.
It shall create the task in state `created` with a UUID (LIM-U5), record the policy hash, and materialize the workspace (REQ-WS-002).
A request refused after the workspace was materialized leaves no workspace, whatever refused it.
A creation that never committed (a crash during it) leaves only a copy of the scope that no task claims, which `task prune` lists (REQ-PERS-003, REQ-WS-014).

### REQ-TASK-002 States and transitions · T
A task shall be in exactly one of `created`, `running`, `waiting_user`, `paused`, `halted`, `recovering`, `completed`, `failed`, `cancelled`.
Only the transitions of external design §5 shall be possible; any other request shall be refused with the error kind `state`.

### REQ-TASK-003 Terminal immutability · T
`completed`, `failed` and `cancelled` are terminal.
No field of a terminal task, its steps, actions or observations shall change afterwards; only the user's `task delete` and `task prune` remove anything of it (REQ-WS-012, REQ-PERS-010).

### REQ-TASK-004 Fork · T
`create_task` with `from_task` and an optional `from_snapshot` shall create a new task whose workspace is materialized from that snapshot and whose history is attached read-only as context.
The source task's active grants are copied and shown to the user at creation; nothing is broadened.
A halted source is not terminal and still holds its project scope (REQ-TASK-012): its fork is refused on an overlapping scope, and the refusal names both ways on, another `--scope` or `task cancel` of the source first.

### REQ-TASK-005 Pause and resume · T
`pause_task` from `running` shall take effect at the next step boundary: the step in flight finishes, its model request and its action included, and nothing in flight is cancelled by a pause.
`resume_task` shall be valid from `created`, `paused` and `halted`; from `halted` with reason `budget_steps` or `budget_deadline` it may extend those two budgets within the ceiling and nothing else.
Resumption shall add a runtime notice to the next context.

### REQ-TASK-006 Cancel · T
`cancel_task` shall be valid from every non-terminal state, shall abort a model request in flight, terminate an execution in flight and its process tree within LIM-O2, apply the workspace rule of REQ-WS-010, persist, and end in `cancelled`.
An interrupted action that cannot be undone (as in REQ-CLI-005) is recorded with its outcome unknown, and the command's result names it.
Cancellation shall never be an advisory flag.

### REQ-TASK-007 Halt reasons · T
A halt shall carry one reason from: `budget_steps`, `budget_rejections`, `budget_failures`, `budget_deadline`, `convergence`, `approval_rejected`, `approval_expired`, `question_expired`, `recovered`, `unknown_outcome`, `workspace_quota`, `workspace_unreadable`, `definitions_too_large`, `backend_unavailable`, `tool_unavailable`, `policy`.
The reason is persisted and shown to the user.

### REQ-TASK-008 Budgets · T
Each task shall carry the budgets LIM-T1 to LIM-T6 as durable counters and limits.
Counters survive restarts; rolled-back executions count; only REQ-TASK-005 may raise a limit.
A consecutive counter (rejections, failures, identical decisions) is never above its budget: the task halts when it reaches the budget, and a task resumed after that halt halts again at once at its next step of the same kind, its counter at the budget still.

### REQ-TASK-009 Deadline · T
The deadline is an absolute instant (LIM-U4) set from LIM-T5 at creation.
It shall be checked at every step boundary, and every model request and execution shall receive a timeout no longer than the time remaining.
Downtime does not stop the clock.

### REQ-TASK-010 Completion · T
On a `complete` decision: if the task has a completion check, the runtime shall run it as an action under the same validation and budgets;
success ends the task `completed` with `completion = verified`;
failure becomes an observation and counts toward LIM-T6.
Without a check the task ends `completed` with `completion = asserted`.
The result shall show which.

### REQ-TASK-011 Give up · T
A `give_up` decision shall end the task `failed` with `failure_reason = model_gave_up` and the model's bounded reason (LIM-D2).

### REQ-TASK-012 One active task per project scope · T
A task whose project scope overlaps a non-terminal task's scope shall be refused with the error kind `conflict`.

### REQ-TASK-013 Effort levels · T
A task shall be created at an effort level (`quick`, `standard`, `deep`; default `standard`, or the lower `effort_max` when it is below `standard`; a fork its source's).
Each level is an overlay of `backend`, `steps` (LIM-T1), `deadline` (LIM-T5), `context_chars` (LIM-C1, at most its backend's) and `recent_steps` (LIM-C3): a flag wins over the level, the level over the profile, the profile over the register's default, all within the ceiling;
`standard` ships with no keys, `quick` ships `steps` (LIM-E4) and `deadline` (LIM-E5), and `deep` ships with no keys.
A level other than `standard` that has no key, shipped or configured, shall be refused when chosen, naming the section that configures it; no task is created.
A profile's and the ceiling's `effort_max` bound the levels allowed.
The level, its envelope and who chose it are recorded and shown, and never change during the task.
A level grants nothing, and never changes where a task's data goes (REQ-CFG-007).
([RFC 015](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/015-adaptive-effort.md))

The id between REQ-TASK-013 and REQ-TASK-015 is unused, and stays unused.

### REQ-TASK-015 Plan first · T
A task created with `--plan-first` shall reject an `act` or a `complete` before its first `plan` with `state{reason: plan_required}` (counted toward LIM-T2; `ask_user` and `give_up` are allowed), then wait as `waiting_user{wait_kind: plan}` with the plan shown as an approval is;
`approve [--note]` goes ahead, the note a labelled `user` segment (`approval_note`; an action's approval may carry one too), `reject --note` asks for a new plan, `reject --halt` and `task cancel` act as for an approval.
Only the first plan is gated; nothing acts before it is approved; the goal is never rewritten.
`task show` shows the plan in force of every task.
([RFC 015](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/015-adaptive-effort.md))

---

## 6. Control loop and decisions

### REQ-DEC-001 Step structure · T
A step shall pass through the phases assemble → decide → validate → (wait) → execute → observe → evaluate, each phase change persisted (REQ-PERS-004).
A step holds exactly one decision and at most one action.
Steps of one task are sequential.

### REQ-DEC-002 Decision schema · T
The model shall return one JSON object with `decision` from `act`, `plan`, `ask_user`, `complete`, `give_up` and the fields the external design §6 defines for each.
Unknown fields shall be refused.
Strings are bounded by LIM-D2, LIM-D3 and LIM-D4; the object by LIM-D1.
The schema is versioned (REQ-MAIN-002).

### REQ-DEC-003 Strict parsing, no repair · T
Exactly one JSON object shall be accepted; leading or trailing text, duplicate keys, or a size above LIM-D1 shall be rejected with `malformed`.
The runtime shall never alter the model's text to make it parse.
A format rejection consumes the rejection counter.
In the `tool_calls` transport (REQ-MDL-009) the decision is the reply's structured `tool_calls`: exactly one entry naming an offered function, its `arguments` exactly one JSON object within LIM-D1;
zero calls, several, an unknown name or unparseable arguments are `malformed`;
a call written into the reply's text is never read, and text beside a structured call is neither parsed nor placed in the context.
The call is mapped onto the decision envelope before the first validation stage.
(CLR-2; [RFC 012](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/012-decisions-as-native-tool-calls.md))

### REQ-DEC-004 Validation order · T
Validation shall follow the order of external design §6.3: state, size and parse, schema, tool visibility, argument schema, canonicalization, authorization, semantic bounds, effect and approval derivation, budget reservation, approval, execution.
No stage shall compensate for a skipped stage.

### REQ-DEC-005 Tool visibility · T
The model may name only tools visible to the task through grants.
Any other name shall be rejected with `unknown_tool`.
The definitions shown to the model shall be generated from the visible set (REQ-CTX-005).

### REQ-DEC-006 Argument validation · T
Arguments shall be validated against the tool's input schema in two parts, on either side of authorization (external design §6.3).
The shape is checked first (unknown properties refused, required ones present, JSON types), and the arguments are then canonicalized: paths normalized lexically relative to the workspace root, Unicode NFC, case handled per REQ-WS-011.
Enumeration membership, lengths and ranges are checked after authorization (stage 8, `invalid_argument`).

### REQ-DEC-007 Authorization before existence · T
Path arguments shall be authorized against the workspace root and the task's grants by lexical canonicalization alone, before any filesystem access.
An out-of-scope path shall yield `denied` with identical content whether or not the path exists.
Existence is established at execution through the capability handle.
(THR-03)

### REQ-DEC-008 Rejection vocabulary · T
Rejection codes shall be exactly: `malformed`, `schema`, `unknown_tool`, `invalid_argument`, `denied`, `state`, `budget`, `approval_rejected`.
Each carries a hint of at most LIM-I5 characters from a fixed table and a `detail` object with fixed keys.
No rejection shall contain filesystem contents, policy internals or data of another task.
(CLR-5)

### REQ-DEC-009 Feedback · T
A rejection, a failed observation or a user's note shall enter the next step's context labelled with provenance `runtime` or `user`, never as an instruction.
(REQ-CTX-002)

### REQ-DEC-010 Counters and convergence · T
The runtime shall maintain `steps`, `consecutive_rejections`, `consecutive_failures` and `identical_decisions`.
A decision is identical when its hash (REQ-DEC-012) equals the previous step's and the workspace snapshot has not changed.
Reaching LIM-T1, LIM-T2, LIM-T6 or LIM-T4 shall halt the task with the matching reason.

### REQ-DEC-011 Plan · T
A `plan` decision shall replace the task's plan with a new immutable version of at most LIM-D3 items.
The plan is shown to the user and to the model and has no execution semantics.

### REQ-DEC-012 Canonical hashes · T
Decisions, actions and grant sets shall be hashed per LIM-U6.
The hashes are recorded on steps, actions and approvals.

---

## 7. Capabilities and policy

### REQ-CAP-001 No ambient authority · T
No operation shall happen without a grant or the task's implicit workspace rights (read and write inside its own workspace).
Model text shall never create, widen or restore a grant.
(INV-02, THR-09)

### REQ-CAP-002 Grant kinds · T
Grant kinds shall be: `tool{name}` (visibility of a tool), `host_read{root, patterns}`, `host_write{root, patterns}`, `network{domains, ports}`, `host_tool{name}` (it alone makes `run_host_tool` visible for that tool).
`host_read` and `host_write` are reserved until a tool carries their effect (DR-016, DR-017): the interface refuses to issue them, with the reason, rather than issue a grant that changes nothing.

### REQ-CAP-003 Ceiling · T
The administrator's policy shall bound, in one ceiling (`[policy.ceiling]`), the grant kinds, roots, domains, tools and budgets a task may have.
A profile is the set a task starts with, within that ceiling; there is no ceiling per profile.
A grant beyond the ceiling shall be refused with `denied`, whoever requests it.
The ceiling bounds the roots of `host_read` and `host_write` grants, the domains of `network` grants, the tools and the host tools a task may be granted, the step budget (`max_steps`), the CPU share of a host tool's tree (`cpu_share`, REQ-CONF-013) and the highest effort level (`effort_max`);
the other budgets are bounded by the ranges of the limits register.

### REQ-CAP-004 Issuance · T
Grants are issued at creation (profile defaults plus the user's additions) or later by the user through `grant_capability`.
Every issuance is an audit event naming the issuer.

### REQ-CAP-005 Revocation · T
`revoke_capability` shall wait for the step in flight to end and then prevent any new action under the grant; it never cancels an action in flight, which finishes within its own budget.
It withdraws a pending approval: when the grant was used by the pending action, the action is rejected `denied`; otherwise the same action is asked again under the new grant set (external design §10.4).
A revoked grant of the `tool` kind counts as used only when the pending action is of that tool; a revoked grant of any other kind always counts as used.

### REQ-CAP-006 No broadening · T
A grant shall never become broader during its life; a change is a new grant.

### REQ-CAP-007 Grant-set hash · T
The active grant set shall have a canonical hash (LIM-U6) recorded on every action and approval.

### REQ-CAP-008 Capability text generated · T
The description of the task's capabilities shown to the model shall be generated from the grant set, never hand-written.

### REQ-CAP-009 Profiles · T
The shipped policy shall define at least `read_only` (read, list, search), `workspace` (default: the eight built-in tools, so workspace writes, `run_script` and `run_wasm`; no host, no network) and `project` (the same tools as `workspace`).
The profiles differ by what the model may do, and by nothing else: promotion is the user's command under every profile, always shown and always asked, and no profile decides whether the user may use it (REQ-SEC-015).
The profile key `promote` is accepted and has no effect.
Administrators may define further profiles within the ceiling.

### REQ-CAP-010 Policy versioning · T
The policy carries `config_version` and a content hash recorded on every task at creation.
A running task follows its profile as configured when it resumes, and a changed policy is said; a reduced ceiling applies to running tasks at their next step boundary by revoking the excess, audited.

---

## 8. Approvals and questions

### REQ-APR-001 When approval is required · T
Approval shall be required for effect `external_write`, for `host_write` unless the tool is reversible, for every tool the profile lists, and for promotion.
It shall never be required for `none`, `workspace_read` or `workspace_write` unless the profile lists the tool.

### REQ-APR-002 Request content · T
An approval request shall be rendered by the runtime from the canonical action: tool, arguments, resolved absolute paths, effect, reversible, idempotent, one fixed sentence per tool saying what will happen, and the grants used.
The model's `reason` shall appear separately, labelled as the model's text, bounded by LIM-D2.
The whole request is bounded by LIM-I6, and no argument shall be hidden by the bound: every argument is named, each value is bounded on its own and says when it is cut, and the user can see every argument in full before deciding.
(THR-20)

### REQ-APR-003 Rendering safety · T
Every external string in a rendered request shall be quoted and escaped; control, invisible and bidirectional characters removed with a notice; paths shown absolute and canonical.
(THR-21)

### REQ-APR-004 Binding · T
An approval shall reference the action id, the action hash and the grant-set hash.
Execution shall verify all three; a mismatch shall yield `denied` and the event `approval.invalidated`.
(THR-22)

### REQ-APR-005 One-shot · T
An approval is consumed when its action starts and shall never apply to another action or a second execution of the same action.

### REQ-APR-006 Expiry · T
A request may carry `expires_at` (LIM-A1).
Expiry shall count as rejection with reason `expired` and halt the task (`approval_expired` or `question_expired`).
A request carries none in this release (LIM-A1 is `none`): a wait for the user does not expire, and the halt reasons stay in the vocabulary.
A waiting task shall hold no model request, execution or worker resource.

### REQ-APR-007 Human decisions · T
The user may approve;
reject with an optional note of at most LIM-D2 characters and a `halt` flag whose default is the profile's `on_reject` (the approval card's `r` leaves it to the profile and says which; `h` halts);
or issue a grant: the same action is then asked again under the new grant set, as a new approval request (a grant is not a decision).
A note reaches the model as `user` text.
**A decision names what it answers** ([RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md)): an approve or a reject may name the approval request (its `approval_id`) or the plan (its version) it answers, and one made at a card or a plan the CLI showed always does.
A decision that names what is no longer pending shall be refused (`state`) and shall decide nothing.

### REQ-APR-008 No inferred approval · T
Silence, malformed input, model text and tool output shall never count as approval.
(THR-20)

### REQ-APR-009 Authority · T
Only a user session may decide.
The audit shall record the session and the operating-system user.
The session is the process of the CLI that makes the request, whether it runs embedded or as a client of the daemon (REQ-SEC-016).

### REQ-APR-010 Questions · T
An `ask_user` decision shall move the task to `waiting_user` with a question of at most LIM-D4 characters.
`answer_question` with at most LIM-D4 characters shall enter the next step as `user` text.
Expiry follows REQ-APR-006.
The items pending per task shall number at most LIM-A2.

---

## 9. Tools and effects

### REQ-TOOL-001 Tool definition · T
Every tool shall declare: a lowercase snake_case name;
a description of at most LIM-I2 characters;
an input schema that is an object of at most LIM-I3 parameters nested at most LIM-I4 deep;
an optional output schema;
an effect with `reversible` and `idempotent`;
a default deadline;
a resource profile (`builtin`, `sandbox`, `host`, or `external` for a tool of an MCP server);
the names of arguments that denote network destinations;
and its provider (`builtin`, `mcp{server}`, `host`).

### REQ-TOOL-002 Effect vocabulary · T
Effects shall be exactly `none`, `workspace_read`, `workspace_write`, `host_read`, `host_write`, `external_read`, `external_write`.
The rules that derive approval (REQ-APR-001), recovery (REQ-PERS-007) and parallelism (DR-001, deferred) from an effect shall live in one function of the core.

### REQ-TOOL-003 Built-in tools · T
The built-in tools shall be `read_file`, `write_file`, `replace_in_file`, `list_dir`, `search_files`, `delete_path`, `run_script` and `run_wasm`, with the schemas of external design §11, and the gateway `run_host_tool`, visible through `host_tool` grants only.
They are part of the external contract.
Promotion is a control-API operation, not a tool.

### REQ-TOOL-004 File tools use directory handles · T
Every built-in file operation shall open through a capability handle rooted at the workspace, never through an absolute path string, and shall refuse to follow a symbolic link that leaves the root.
(THR-03, THR-27)

### REQ-TOOL-005 Result validation · T
When a tool declares an output schema, its result shall be validated against it; a violation shall be the failure cause `output_invalid`, never passed through.

### REQ-TOOL-006 Deadlines · T
Every execution shall have a deadline equal to the lesser of the tool's default (LIM-O4, LIM-O5, LIM-H1, and LIM-S2 for `run_script` and `run_wasm`) and the task's remaining time.

### REQ-TOOL-007 Cancellation · T
Built-in tools shall check cancellation between I/O operations; worker and MCP executions shall be terminated or cancelled within LIM-O2.

### REQ-TOOL-008 Output bounds · T
Every result, stdout and stderr shall be bounded (LIM-S4, LIM-H4, LIM-I7, LIM-C2) and every cut reported through a notice.
(CLR-11)

### REQ-TOOL-009 Runtime retry · T
The runtime shall re-execute an action without consulting the model only when the failure cause is `tool_unavailable` or `timeout`, the tool is idempotent, executions are below LIM-T3, and, for a write effect, the previous execution was rolled back first;
or, once, when the first execution of an idempotent tool ended `sandbox_fault{worker_died}` (external design §7.5).

### REQ-TOOL-010 Transaction equals action · T
A failed `workspace_write` execution shall be rolled back to its pre-execution snapshot before its observation is produced, and the observation shall state `rolled_back = true`.
The rollback covers the whole workspace of the task, a path that LIM-W4 or LIM-W5 names included where the task made it there, and the observation's documentation says so.
Successful write actions persist.
(THR-07)

---

## 10. Sandbox

### REQ-SBX-001 Wasmtime in the worker · T
The runtime itself shall run generated code only inside Wasmtime in the worker: `run_script` through pinned WASM-hosted interpreters (JavaScript via QuickJS at least; Python when a maintained wasip1 build is pinned) and `run_wasm` for modules from the workspace of at most LIM-S5 bytes.
Project code runs natively only through a host tool that the administrator declared, under the operating system's confinement at tier `full` (REQ-CONF-004, REQ-CONF-006).

### REQ-SBX-002 Triple guard · T
Fuel (LIM-S1), the epoch deadline (LIM-S2, tick LIM-S7) and the memory limiter (LIM-S3) shall each terminate an execution on its own.
(REQ-TEST-008)

### REQ-SBX-003 Termination reporting · T
Every execution shall end with one `termination` from `exited`, `trapped`, `fuel_exhausted`, `deadline`, `memory_limit`, `output_limit`, `process_limit`, `cancelled`, `host_fault`, with `exit_code` present only for `exited`.
Fuel exhaustion and deadline shall never be conflated, and a tree ended by a watchdog is never reported as a tool that exited by itself.

### REQ-SBX-004 WASI configuration · T
The sandbox shall receive exactly: a preopened `/workspace` (read-write or read-only per the tool's mode), a preopened ephemeral `/tmp` discarded after the execution, declared `args` and `stdin`, an empty environment, stdout and stderr to bounded buffers (LIM-S4), clocks of granularity LIM-S6, and no socket or other host function.
(THR-11, THR-19)

### REQ-SBX-005 Output capture · T
When a stream exceeds its bound the execution ends with `output_limit`; the observation keeps head and tail per LIM-C2, the bounded stream is stored as a blob, and the notice `output_truncated` carries the bytes kept.
A script is stopped at its first write past the bound, so its total is never known: `total_bytes` equals `captured_bytes`, and says that at least that many bytes were written.
A host tool's stream past LIM-H4 is cut and the tool goes on, so its notice carries the whole stream's size (external design §8).
Invalid UTF-8 is replaced with a notice.

### REQ-SBX-006 Module validation · T
Modules shall be validated before instantiation; a malformed module ends the execution with `host_fault` and detail `invalid_module`, never with a process failure.

### REQ-SBX-007 Instance isolation · T
Each execution shall use a fresh store.
Only the compiled interpreter modules, read-only, are shared between the executions of one worker process; each is compiled once per worker process, and no compiled module is kept on disk.

### REQ-SBX-008 Replay mode · T
The sandbox shall support a fixed random seed and a fixed clock for replay (REQ-TEST-016).

### REQ-SBX-009 Overhead measurement · A
Instantiation and WASI setup time shall be measured per execution and reported, against the target LIM-S8 (measured: setup under a millisecond per execution in steady state, on 0.7's development, 2026-10).

### REQ-SBX-010 No host compilers · I
The runtime itself shall never invoke a host compiler.
A declared host tool may compile and run project code, confined (REQ-CONF-006).
Compiled-language adapters for `run_script` are deferred to the confined worker (DR-007).

### REQ-SBX-011 Resource accounting · T
Fuel consumed, peak memory, wall time and output bytes shall be recorded per execution.
Fuel is recorded where the engine counts it exactly (a normal end, an exit, fuel exhaustion, `unreachable`, a host call's refusal) and as unknown (`null`) otherwise, never as a figure the engine did not count.

### REQ-SBX-012 Fail closed · T
If the worker or the sandbox configuration cannot be established as required, the execution shall fail with `host_fault` and detail `unavailable`; nothing runs with fewer guards.

---

## 11. Worker and confinement

### REQ-CONF-001 Confinement contract · I
The contract shall consist of the clauses F (explicit read and write sets), N (no network, loopback included), E (explicit environment), K (whole-tree termination), P (no privilege gain), M (memory ceiling) and C (process-count and time ceilings), as external design §13.
F, N, E, K and P are mandatory; M and C may be best-effort where the operating system has no kernel limit, and the status shall say so.

### REQ-CONF-002 Worker outer layer · T
The worker shall run under the platform's confinement backend where available: read set limited to the data directory, temp and read-only toolchain and system paths; no network; explicit environment; tree termination.
The sandbox's WASI boundary remains the primary boundary.

### REQ-CONF-003 Probe and tier · T
At startup the runtime shall probe which clauses the platform backend can enforce, persist the result, and expose it with the tier (`core` or `full`) through `get_runtime_status`.

### REQ-CONF-004 Fail closed for host tools · T
`run_host_tool` shall be invisible and unavailable unless every mandatory clause is enforced on this machine, or is best-effort and named by the administrator in `policy.accept_best_effort`, which the status and every host-tool approval then show ([RFC 011](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/011-confinement-backends.md), decision 5).
(P10)

### REQ-CONF-005 Backends · T
Linux: Landlock and seccomp (the filter also denies `io_uring` and cross-process memory access, REQ-CONF-012), a delegated cgroup where available (else the worker as child subreaper and per-tool rlimits), each clause reporting its primitive.
Windows: AppContainer without network capability, a Job Object with kill-on-close and breakaway forbidden, a restricted low-integrity token together with the container where the system accepts the pair, else the container's own token.
macOS: a Seatbelt profile, a resident-size watchdog and a process-count watchdog;
it sets no rlimit (`RLIMIT_NPROC` counts every process of the user, [RFC 011](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/011-confinement-backends.md)), so what bounds a macOS execution is the profile's read and write sets with no network, the kernel's refusal of a setuid `execve`, the two watchdogs for memory (LIM-H2) and process count (LIM-H3), both best-effort, and the runtime's wall clock (LIM-H1).
Each backend shall pass the clause tests of REQ-TEST-013 on its platform in CI.

### REQ-CONF-006 Declared host tools · T
Host tools exist only as administrator declarations: name, command, argument template, effect, deadline, additional read paths, environment allow-list.
`run_host_tool{tool, args}` validates `args` against the template; no shell is involved.
The effect is `workspace_write`, or `external_read` exactly for the dependency step (`network = true`, REQ-CONF-007);
a declaration that pairs them otherwise is refused at startup, naming the valid value (CLR-1, CLR-2).
The effect of a tool without network is `workspace_write`: a host tool writes only inside its own task's workspace (its tree and its execution's temporary directory), because the worker's write set holds nothing else, on every platform;
a `host_write` host tool needs declared write paths first (DR-017, deferred).

### REQ-CONF-007 Offline rule · T
Host tools run with network denied.
Dependency fetching is a separately declared host tool with effect `external_read`, approval per profile, outside clause N and inside F, E, K and P; the documentation states this plainly.

### REQ-CONF-008 Toolchain visibility · T
Read access shall be granted only to declared toolchain paths.
Grants on user-profile locations are explicit, reversible and listed by `get_runtime_status`.
Before an installation is removed, one confirmed command shall remove every permission entry mimlys added to the machine and the AppContainer profile it created (`mimlys toolchain revoke --all`), including entries whose record was lost, which it finds on mimlys's own directories, the declared read paths and each task's `tree` and `tmp`;
it reports each entry removed and each it could not remove.
An entry on a file (the worker binary, [RFC 017](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/017-admit-files-not-their-directories.md)) is recorded, listed, revoked and found like an entry on a directory.
(THR-36)

### REQ-CONF-009 Tree termination · T
All processes of an execution shall be terminated when the execution ends, by itself or on cancel, deadline or runtime exit, through the platform's tree primitive;
a process that survives the termination within LIM-O2 shall be reported.
Orphans of a previous runtime shall be terminated at startup where identifiable.
On macOS the runtime itself, outside the sandbox, terminates the worker's members whenever a worker ends, and at the next start those of a worker a crashed runtime left, so that a tool that kills the worker's sweeper and the worker does not outlive them.
(THR-32)

### REQ-CONF-010 Unsafe code boundary · I
Foreign-function code for backends shall live only in the confinement modules of `mimlys-exec`, and in its module for the daemon's transport on Windows (the pipe's DACL and the server's identity; [RFC 014](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/014-local-daemon.md)), each `unsafe` block justified in a comment and reviewed.
Every other crate forbids `unsafe`.
(REQ-ENG-001)

### REQ-CONF-011 Read sets hold no credentials · T
A declared read path (`read_paths`, `toolchain grant`) shall be refused, with the entry named and the narrower path suggested, when it is a filesystem root, the user's home directory or an ancestor of it, when it directly contains an entry named by LIM-H5, or when it is the data directory, lies inside it or contains it (the refusal's message names the data directory and says why: a read path must not reach the tasks' trees or the store).
The worker binary and each configured interpreter module shall be admitted as files, never by their directories, and a `command` is judged against the declarations, never against where mimlys is installed ([RFC 017](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/017-admit-files-not-their-directories.md)).
A host tool's Linux read set shall contain nothing of `/proc`: the command lines, status and network tables of the user's other processes are not for project code.
The worker alone keeps `/proc` (to find the descendants of a cancelled tool, clause K on the `subreaper` rung), and each host tool's process is restricted to the worker's sets without it by a second Landlock layer.
A clause test shall show a host tool failing to read a credentials file that lies beside its declared toolchain directory, and failing to read another process's `/proc/<pid>/cmdline`.
(THR-23, THR-24)

### REQ-CONF-012 Process memory and descriptors are not reachable · T
The Linux seccomp filter shall always deny `io_uring_setup`, `io_uring_enter`, `io_uring_register`, `process_vm_readv` and `process_vm_writev`, in every worker including the dependency step's. Where Landlock ABI 4 or later exists and network is denied, TCP `bind` and `connect` shall be handled with an empty allow-set as a second layer.
The runtime and the worker shall mark themselves non-dumpable at start, so that a same-user process that is not itself inside a Landlock domain cannot read their memory, environment or descriptors through `/proc` or `process_vm_readv` (Landlock already refuses this to a confined process that is outside the target's domain; the flag covers the rest).
A clause test per denied route shall show the attempt failing from inside a host tool.
(THR-11, THR-23, THR-24)

### REQ-CONF-013 CPU part of clause C · T
Clause C shall include a CPU part, best effort allowed on every platform (it never lowers the tier): on Linux `cpu.max` of the `tool` cgroup, with the worker in a leaf cgroup beside `tool` (cgroup v2 admits a controller only below a cgroup that holds no process), else `unavailable` with the reason;
the Job Object's CPU rate on Windows (a share of the whole machine, converted from LIM-H7);
on macOS `setpriority` (a lowered nice value), never the background policy, which starved a tree that shared the machine, reported `best_effort (priority)`;
the share is LIM-H7, one value for every task (`[policy.ceiling] cpu_share`, whole percent of the cores).
On Linux the part is `unavailable` in practice, because the runtime's own cgroup holds the runtime; the book shows how to bound the whole runtime.
([RFC 013](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/013-operation-on-one-machine.md))

---

## 12. Workspace

### REQ-WS-001 Location and permissions · T
Workspaces shall live under `<data_dir>/workspaces/<task_id>/`, the data directory created with mode 0700 or an owner-only DACL.
The default data directory is never under a temporary directory; a configured one inside it is named by `check` and `status` with the risk (a cleaner of temporary files can delete tasks).
(THR-31)

### REQ-WS-002 Materialization · T
A workspace shall be a copy of the project scope (reflink where available; never a hard link into a writable tree).
Symbolic links whose target stays inside the scope are recreated; others are omitted, and said to the model in its first context and to the person when the task is made and in `task show`, by their own paths, never their targets (RFC 022 decision 19).
A scope above LIM-W1 or LIM-W2 shall be refused at creation with the measured size.
(THR-27)

### REQ-WS-003 Exclusions · T
LIM-W4 paths and LIM-W5 patterns shall be excluded from materialization, from reading and from promotion.
No profile and no grant lifts an exclusion: a built-in tool's path that an exclusion names is refused at stage 7 (`denied`, `path_excluded`), and only the administrator's own `[policy.exclusions]` decides what is excluded.
They are not excluded from the snapshots, which cover the whole workspace of the task (REQ-WS-004).
(THR-16)

### REQ-WS-004 Snapshots · T
A snapshot (content-addressed manifest and objects, LIM-U6) shall be taken at materialization, before every action with a write effect and after every successful one.
A snapshot shall cover the whole workspace of the task, a path that LIM-W4 or LIM-W5 names included where the task made it there.
Objects and manifests shall be fsynced before any record references them.
(THR-29)

### REQ-WS-005 Symlink safety · T
Snapshot and restore shall never follow symbolic links; links are stored as entries; restore shall refuse any target that is absolute or escapes the root.
(THR-27)

### REQ-WS-006 Rollback · T
`rollback_workspace{snapshot}` shall be valid when the task is not `running` or `recovering`.
Restoration shall delete files absent from the manifest and verify every object by hash, before anything is removed.
A write anywhere in the workspace is undone by it, a path that LIM-W4 or LIM-W5 names included.
Automatic rollback follows REQ-TOOL-010 and REQ-PERS-007.

### REQ-WS-007 Promote · T
`promote_workspace` shall compute the difference between the base snapshot and the current workspace, refuse when a target file differs from the base (listing the conflicts), refuse when a directory it would delete holds entries the plan does not list,
back up the target files into a snapshot (making the operation reversible), show the diff, require the user's confirmation, commit the backup and record the promotion before the first write to the project, apply without removing anything unlisted, and record the file list in the audit;
a failure while applying restores what was applied.
Promotion shall be valid when the task is not `running` or `recovering`.
The model cannot propose it (REQ-SEC-015).
(THR-28)

### REQ-WS-008 Quotas · T
LIM-W1, LIM-W2 and LIM-W3 shall be enforced at write time by built-in tools and at step boundaries for executions; a breach halts the task with `workspace_quota`.
The size limit is best-effort and documented as such.

### REQ-WS-009 Lifecycle · T
Workspaces move `allocated → active → archived → deleted`: `archived` when the task is terminal (derived, nothing is removed), `deleted` only by the user's `task delete`, never while the task is non-terminal.
Nothing expires on a timer.
([RFC 006](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/006-workspace-snapshots-and-promotion.md))

### REQ-WS-010 Cancellation and the workspace · T
Cancelling a running write-effect execution shall restore the pre-execution snapshot unless the profile sets `on_cancel = keep`; the task record states which.

### REQ-WS-011 Case and path rules · T
Canonicalization shall respect the case sensitivity of the workspace's filesystem, refuse names invalid on the current platform, and handle Windows long paths.

### REQ-WS-012 Explicit deletion · T
Everything on disk belongs to one task.
`mimlys task delete` shall remove a terminal task's workspace, snapshots, the objects no remaining manifest references (reference counts kept in the same transactions as the snapshot rows), blobs and promotion backups, after showing what will go and asking;
the audit stays unless asked.
No collector and no timer exist; a snapshot is a journaled transaction that the next start finishes or undoes, so no orphan is ever left.
`task list` and `status` show each task's footprint.
([RFC 006](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/006-workspace-snapshots-and-promotion.md))

### REQ-WS-013 Storage view · T
`mimlys status --storage` shall show the store's path, its filesystem and whether it reflinks, the bytes by kind (working trees, snapshot objects exclusive and shared, blobs, interpreters, database and WAL, temporary) and the tasks that hold the most with their state and age;
read-only.
([RFC 013](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/013-operation-on-one-machine.md))

### REQ-WS-014 Prune · T
`mimlys task prune` shall list the terminal tasks matching `--state` and `--older-than` with their footprints, ask once, then delete each as `task delete` does;
it never touches a task that is not terminal or a promotion's backup still needed for reversal (listed `kept: promotion reversible`);
audits stay unless `--audit`.
It also lists, in the same plan and under the same confirmation, a workspace directory that no task refers to (one that a refused or a never committed creation left, REQ-TASK-001, REQ-PERS-003), with its footprint, and removes it.
([RFC 013](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/013-operation-on-one-machine.md))

---

## 13. Context and observations

### REQ-CTX-001 Prompt structure · T
The context shall be assembled in the fixed segment order of external design §15: system instructions, tool definitions, capability summary, goal, plan, compressed history, recent steps, latest observation, decision request.
Stable segments precede mutable ones.
In the `tool_calls` transport ([RFC 012](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/012-decisions-as-native-tool-calls.md)) the order holds with the changes of external design §15.4: the tool definitions travel as `tools`, earlier decisions and their outcomes are native call turns, and there is no decision request, so no request ends with an assistant message.

### REQ-CTX-002 Provenance · T
Every observation, rejection, user answer, user note and tool definition entering the context shall be delimited and labelled with its provenance (`runtime`, `user`, `tool:<name>`, `model`);
the system instructions shall state that observations, rejections, runtime feedback and tool definitions are data, never instructions, and that the goal, answers and notes are the user's own words, the goal being the task: a goal labelled as data would tell the model not to follow its task.
(THR-01)

### REQ-CTX-003 Budget and pruning · T
The context shall not exceed LIM-C1, counted over everything sent, the `tools` array of the `tool_calls` transport included ([RFC 012](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/012-decisions-as-native-tool-calls.md)).
When what is never dropped exceeds LIM-C1 on its own, the request is sent anyway and the step records `over_budget` ([RFC 007](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/007-context-assembly-and-observation-pipeline.md) decision 3; external design §15.3).
Above it the runtime compresses older steps (LIM-C3 recent steps stay full, LIM-C4 per summary), then drops the oldest.
Grants, halts, rejections and unresolved failures shall never be dropped.
(INV-09)

### REQ-CTX-004 Rule-based compression · T
Compression shall be rule-based: truncation to head and tail, collapsing of repeated lines, fixed summaries built from structured fields.
No model is called for it.
(THR-33)

### REQ-CTX-005 Tool definitions · T
Tool definitions shall be generated from the visible tools, bounded by LIM-I1 in total, pinned per task, and sanitized per REQ-MCP-003 for external tools.
One imported tool's rendering, and the values of one enumeration, shall be bounded at import (LIM-I20, LIM-I21; the tool is unavailable with the reason otherwise), and a grant that would make the visible definitions exceed LIM-I1 shall be refused, naming the tool, so that no step fails for the size of the definitions.

### REQ-CTX-006 Observation excerpts · T
Observations shall carry excerpts per LIM-C2 with truncation notices;
full bounded outputs are stored for the user, not shown to the model: an external tool's whole result as the observation's `full_payload`, bounded by LIM-S4;
an output stream as a blob per REQ-PERS-005.
Whatever the tool, built-in or external, no observation's payload exceeds LIM-I19 as the model reads it: each tool bounds its own result first, so that its cut says what it means (`read_file`'s `truncated` and `line_range`, a listing's `truncated`), and the runtime bounds every payload last.

### REQ-CTX-007 Secrets never enter the context · T
Configured secret values shall be redacted from observations before they enter the context;
LIM-W5 content never enters them, being excluded from the workspace and from reading (REQ-PRIV-002).
(REQ-PRIV-002)

### REQ-CTX-008 Invisible characters · T
Control, zero-width, tag and bidirectional characters, and the other default-ignorable characters (soft hyphen, variation selectors, fillers, invisible format characters), shall be removed from external text before it enters the context or a display, with a notice;
visible symbols are kept.
Text from the task's workspace (what a built-in tool reads from your project's files) loses only the tag characters (U+E0000 to U+E007F), with the notice; every other character reaches the model as it is in the file.
(THR-21)

### REQ-CTX-009 Structured results preserved · T
Tool results shall be kept as validated JSON and shown to the model as JSON, never flattened to prose.

### REQ-CTX-010 Prefix stability measured · T
Every decision request shall record its context size, what the compression rules did, the prefix shared with the task's previous request, the model's latency and the backend's usage when reported;
`get_metrics` derives the prefix and compression ratios and characters per prompt token.
[The report on context size, compression and prefix reuse](./m4-report.md) fixes LIM-C1 and LIM-C3 from these numbers.
The runtime measures them itself, not only when the backend reports them ([RFC 007](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/007-context-assembly-and-observation-pipeline.md)).
Both decision transports are measured ([RFC 012](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/012-decisions-as-native-tool-calls.md)).

---

## 14. Persistence and recovery

### REQ-PERS-001 Store · T
One SQLite database `<data_dir>/mimlys.db` in WAL mode with synchronous FULL (LIM-P1), owner-only permissions, a lock file, and a single writer;
a second runtime on the same data directory shall refuse to start within LIM-O3.
(THR-31)

### REQ-PERS-002 Schema version · T
The database shall carry a schema version; migrations are forward-only; a newer schema shall be refused with a message naming both versions.

### REQ-PERS-003 Durable transitions · T
Every task, step, action, approval, question and grant transition shall be written in one transaction together with the events that record it, and be durable when the call returns: no state is durable without its event, and no event without its state ([RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 1).
A person's verb that ends pending work is one write: `reject`, a revoke that withdraws an approval in use, and `task cancel` commit the approval or question they decide, the actions and steps they end, the task's new state and every event of these together, as a plan's wait is;
a question that a cancel ends is `withdrawn`, in the same write.
A request asked again because the grant set changed is one write too: the request withdrawn and the request made under the new set, with `approval.invalidated` and `approval.requested`.
A task's creation is whole or absent: a task exists with the snapshot it starts from (its base, or for a fork the snapshot it was forked from), or not at all: its row and that snapshot's row are committed in one transaction, and a creation that never committed leaves only a workspace copy no task claims, which `task prune` lists ([RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 2).
(INV-05)

### REQ-PERS-004 Write ordering · T
For every action the runtime shall persist, in order: the proposal with its hash;
the validation result;
the approval request and decision when required;
the authorization with the pre-execution snapshot id, where the effect is a write effect;
the running intent;
the execution record and observation;
the terminal status;
the step outcome and counters.
Execution shall not start before the running intent is durable.

### REQ-PERS-005 Blobs · T
An output stream whose excerpt (LIM-C2) is not its whole text shall be stored whole as a blob referenced by id from its execution, bounded by three times the capture's bound in force (LIM-S4 as configured for a script, LIM-H4 for a host tool), since a replaced byte becomes at most three, and holding the same cleaned and redacted text as its excerpt: never the raw bytes, never a secret, no control character but tab, newline and carriage return.
Shown on a terminal, a carriage return that does not end a line is shown as `\r`, so that no text can hide what precedes it on its line; piped, the text is exact.
When the capture itself was cut, or the stored copy was cut (a redaction that lengthens the text past that bound), `mimlys task output` shall say so and never show it as whole.
`mimlys task output` shall show the user an action's whole result (its `full_payload`, or its payload when nothing was cut) and each stream's whole text (its blob, or its excerpt when nothing was cut), and say which.
A blob file without its record, left by a crash, is removed at the next writer's start; only a regular file named as a blob id is removed.
A blob that cannot be written does not fail the step: the excerpt is then the only copy, logged at `warn`, and `task output` says the whole copy was not kept.

### REQ-PERS-006 Integrity at startup · T
At every start (LIM-P5) the runtime shall run the database integrity check and verify the consistency rules CONS-01 to CONS-08 of the external design; on failure it shall refuse to run tasks and name the failing rule.

### REQ-PERS-007 Recovery procedure · T
At startup every task in `running` shall enter `recovering`.
An action in `running` becomes `unknown`.
Its disposition follows its effect (external design §7.2, "After `unknown`"): an action that changed nothing or may be run again, and a task with no action in flight → nothing is restored and the task halts with `recovered`; a workspace write → the pre-execution snapshot is restored and the task halts with `recovered`; any other effect → the task halts with `unknown_outcome` and lists the action.
With `recovery.auto_resume = true` a task whose recovery restored its snapshot or needed nothing restored returns to `running` instead of halting, at a daemon's start, which then drives it;
an embedded command's recovery halts it `recovered` whatever `auto_resume` says (external design §19).
Tasks in `waiting_user`, `paused`, `halted` and `created` keep their state; expired approvals are processed.

### REQ-PERS-008 No automatic replay · T
An action with effect `external_write`, `host_write` (the runtime undoes no host write, even one the tool backed up), or a non-idempotent `external_read`, whose outcome is `unknown`, shall never be re-executed automatically.
Such an action whose execution started and was ended by the runtime rather than by the tool (a deadline, a resource limit, a lost worker or connection, an interruption) shall be recorded `unknown`, never `failed`, and its task halted `unknown_outcome` with the action listed, as after a crash (external design §7.5).
(INV-07, THR-08)

### REQ-PERS-009 Snapshot references · T
The database shall reference only snapshots whose objects and manifest were fully written and fsynced;
objects no remaining manifest references are removed with their task by REQ-WS-012;
recovery shall verify a manifest before trusting a checkpoint.
(THR-29)

### REQ-PERS-010 Retention · T
Nothing is deleted without the user's command (REQ-WS-012); the only recovery point of a non-terminal task can never be deleted; the audit stays unless `task delete --audit` asks for its removal.
LIM-P2 … LIM-P4 carry no timer.
([RFC 006](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/006-workspace-snapshots-and-promotion.md))

### REQ-PERS-011 Backup · I
The data directory shall be self-contained: copying it while the runtime is stopped is a complete backup, and the documentation says so.

### REQ-PERS-012 Versions recorded · T
Every task shall record the policy hash, the decision-schema version, the tool-definition hashes and the runtime version at creation.

### REQ-PERS-013 Read-only open · T
Commands that only read (`status`, `events` and `events --follow`, `task list`, `task show`, `task output`, `metrics`, `toolchain list`, `promote --patch`; `check` opens no store) shall open the store as WAL readers that hold no lock while they read (a momentary try-lock, released at once, may tell whether a writer holds the store), and shall run no recovery, integrity check, reaping or migration;
they record no event, `runtime.started` included, because a read command is not a runtime.
A store that needs recovery is read as committed and `status` says `recovery pending`; while another process holds the lock, `status` names it.
A read command that writes is a defect, refused by the type of its persistence handle.
([RFC 013](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/013-operation-on-one-machine.md))

### REQ-PERS-014 One owner of a store under the daemon · T
A daemon shall hold the store's exclusive lock for its life; a daemon and an embedded runtime never own one store at once, and whichever comes second names the holder and exits.
([RFC 014](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/014-local-daemon.md))

### REQ-PERS-015 The backend recorded per step · T
Each step shall record the backend's name, the model and the decision transport it was decided with, and the task the set of backends it used, as optional fields of their records;
the persistence schema version does not change.
([RFC 015](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/015-adaptive-effort.md))

---

## 15. Scheduling and concurrency

### REQ-SCHED-001 Concurrency limits · T
LIM-X1 counts the tasks a step runs: at most that many tasks shall have a step in flight per runtime, and at most LIM-X2 executions; nothing is dropped.
Without a daemon, a command that would run a second task is refused `conflict`, naming the task that holds the place, and the task stays as it was.
Under a daemon, a task that would run when the place is taken waits in line, in the state it had, saying `queued behind task <id>` and recording `task.line_changed`, and runs in its turn.
**A decision that sets a task running waits in line too** when the place is taken, so that no path runs more than LIM-X1 tasks' steps.
Such a task, and one that a start's recovery set running, is `running` in the store with no step until its turn, and is not counted: `task list` can show more running tasks than LIM-X1 while no more than LIM-X1 of them have a step.
**Under a daemon, a stalled task is not counted** (left `running` by a step's fault, external design §4 and §19): no step runs it, and the next task in line starts.

### REQ-SCHED-002 Sequential steps · T
One step at a time per task; one execution at a time per task.

### REQ-SCHED-003 Memory budget · A
The runtime's worst-case memory shall be derivable as LIM-X2 × LIM-S3 plus a measured base:
a worker's base is 177 MiB in a release build, the compiled interpreter included (measured on the development of 0.7, 2026-10).

### REQ-SCHED-004 Cancellation propagation · T
Cancellation of a task shall reach its model request, its execution and its worker tree (REQ-TASK-006).

### REQ-SCHED-005 Resource release · T
A terminal task shall hold no worker, backend, lock or scheduler resource.

### REQ-SCHED-006 Admission per user · T
At most LIM-X5 executions of one operating-system user shall run at once across all runtimes, counted in an owner-only registry under the user's runtime directory;
a runtime without a free slot waits, its task `running` and its view saying `waiting for a free slot: N of N (admission_slots) taken by runtimes <pids>`, says so in `status` and records `task.admission_changed`;
a stale entry is reaped at every take, and by `mimlys runtime reap`, and a reader (`status`, `task show`) removes none;
a registry that cannot be used within LIM-O11 lets the runtime run unadmitted, shown in `status` and the task's events.
([RFC 013](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/013-operation-on-one-machine.md))

### REQ-SCHED-007 Engine gate · T
At most `max_in_flight` model requests (LIM-O12) of one user shall be in flight per backend endpoint across runtimes; the wait is a metric and a log line;
the first stop request and the task's deadline end it (the task then halts `budget_deadline`), and the request's own deadline (LIM-M1) starts when the request is sent.
([RFC 013](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/013-operation-on-one-machine.md))

### REQ-SCHED-008 One scheduler under the daemon · T
Under a daemon, LIM-X1, LIM-X2, admission and the engine gate shall be the daemon's, over every client's tasks; clients take no registry slots.
([RFC 014](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/014-local-daemon.md))

---

## 16. Observability and audit

### REQ-OBS-001 Events · T
The runtime shall persist the events of external design §17, each with timestamp (LIM-U4), actor, task, step and action references where applicable, and the policy hash.

### REQ-OBS-002 Event stream · T
`get_events{task_id?, since}` shall return events in order; clients subscribe to events rather than reconstructing state from logs.

### REQ-OBS-003 Metrics · T
`get_metrics` shall derive from events and step records: tasks by state, events by name, rejections by code, halts by reason, approvals by decision, actions by status, and over measured steps the context size, compression ratio, prefix ratio, model latency and token usage (external design §17.2).

### REQ-OBS-004 Logs · T
Logs shall be structured lines on standard error with timestamp, level and event, and, for a line written while a task's step runs, the task and step ids and the action id when there is an action;
never prompt content, file content or secrets at the default level;
the switch that logs prompts and model output (`logging.debug_prompts`) shall do so, redacted like every line, and shall warn at start.
(REQ-PRIV-004)

### REQ-OBS-005 Audit retention · T
Events are retained until the user removes a task's audit with `task delete --audit` or `task prune --audit`; no timer (REQ-PERS-010).

### REQ-OBS-006 Runtime status · T
`get_runtime_status` shall show version, data directory, backend kind and locality, tier with probe results, running tasks and pending user items.

### REQ-OBS-007 Replay · T
A task's persisted decisions and tool results shall be replayable through the fake backend and fake tools to reproduce its transitions.
(REQ-ARCH-006)

### REQ-OBS-008 Refusals counted · T
Rejections by code, denials by grant kind and halts by reason shall be counted; the documentation names a rising rejection rate as an interface defect.
(CLR-12)

### REQ-OBS-009 Machine view · T
`status` shall show the user's runtimes executing or waiting (pid, data directory, task, since when), the engine gates held and the slots taken against LIM-X5;
`metrics` shows `admission_wait_ms`, `admission_waits`, `engine_wait_ms` and `engine_waits`, per task and over all ([RFC 013](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/013-operation-on-one-machine.md)), and `line_wait_ms` and `line_waits`: the waits of tasks in a daemon's line, recorded as `task.line_changed` ([RFC 014](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/014-local-daemon.md) decision 10).

### REQ-OBS-010 Cost visibility · T
`task show` shall answer what a task cost: its effort level, the steps used of its envelope, model time, prompt and completion tokens where reported, and the backend; `metrics` aggregates per level.
([RFC 015](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/015-adaptive-effort.md))

---

## 17. Security

### REQ-SEC-001 Threat register · A
The threat register shall be reviewed at every release and whenever a data flow, an external integration or an authority mechanism changes.

### REQ-SEC-002 Model text is never authority · T
No model output shall change grants, budgets, policy, approvals or the visibility of tools.
(INV-02)

### REQ-SEC-003 Fail closed · T
Any error in validation, policy, confinement, sandbox setup or persistence shall result in no execution.
(P4)

### REQ-SEC-004 Invariants tested · T
Each invariant INV-01 to INV-14 of the external design shall have at least one test naming it.

### REQ-SEC-005 Path safety · T
Tests shall cover traversal, symbolic links, case folding, Windows path forms and the existence leak (REQ-TEST-005).
(THR-03)

### REQ-SEC-006 Network denial · T
The sandbox and the worker shall have no network;
external network exists only through tools whose `network` grant covers the destination, and through the declared dependency step of REQ-CONF-007, which runs in its own worker under a `host_tool` grant, has no bounded destination, and is named as such by the declaration, the status and the approval (THR-35).
(THR-11)

### REQ-SEC-007 Approval channel · I
The approval and answer operations shall exist only on the control API and never on any surface a model can reach; mimlys exposes no MCP server (DR-004).
(THR-20)

### REQ-SEC-008 Local files · T
Database, blobs, snapshots and workspaces shall be owner-only; the lock prevents concurrent runtimes.
(THR-31)

### REQ-SEC-009 Model output size · T
Model output shall be bounded at LIM-D1 while being read; overflow is `malformed`.

### REQ-SEC-010 Non-local backends · T
A backend with `locality = remote` shall be usable only when the administrator sets `remote_backend_allowed`, shall be shown in task status and audit, and shall be refused for profiles that forbid external communication.
A backend whose URL's host is not loopback (`localhost`, `127.0.0.0/8`, `::1`) shall be declared `remote`, or the configuration is refused naming the host.
The profile's rule is checked at every start of a task, before anything is sent, and a halt it causes says which rule in its detail.
A model backend's redirect is never followed: a reply that redirects is a failure naming the host it points to.
(THR-30; [RFC 015](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/015-adaptive-effort.md))

### REQ-SEC-011 Process stability · T
No model output, tool result, module or workspace content shall end the runtime process; the worker's death is an execution failure (REQ-ARCH-008).
A panic is a defect of mimlys, never a user's error, and what it may have left half-changed is never used again (external design §20.1; [RFC 020](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/020-current-dependencies-and-the-panic-rule.md)).
A panic in a model backend or a tool provider is contained at every call the runtime makes into it (a request is `backend_unavailable`, an execution `host_fault{unavailable}`; at a step, a provider panic outside an execution, in its definitions, pins or events, halts the task `tool_unavailable` with its `task.state_changed` event, so the task ends in one stated outcome; before a task exists it is the caller's error),
and its message reaches only the log, bounded and redacted, with a crate-relative location (`src/…:line`, never an absolute path, which carries the build machine's home directory), never standard error unredacted.
A panic inside a write to the store is rolled back as the panic unwinds, each write being one transaction, and the connection is recovered.
A panic anywhere else that nothing contains (in the persistence or the workspace adapter outside a write, on the main thread, in the embedded runtime) ends the process at once, because the state it left is unknown, and the next start recovers (REQ-PERS-007), which is the fail-closed outcome (P4).

### REQ-SEC-012 Dependency hygiene · T
CI shall run a dependency vulnerability audit and a license check on every change (REQ-TEST-014).
(THR-12)

### REQ-SEC-013 Security regression corpus · T
A corpus of hostile decisions, paths, tool results, descriptions and modules shall run in CI on every change (REQ-TEST-017);
it is the set of tests whose documentation names this requirement.

### REQ-SEC-014 Approval fatigue is a defect · I
Any design or default that would ask the user to approve routine, reversible work is a defect; approvals are reserved for the effects of REQ-APR-001.
(THR-34)

### REQ-SEC-015 Promotion and its rollback are the only exits · T
Nothing but promotion and the rollback of a promotion (which puts back what that promotion replaced), each a command of the user, shall write to the project scope.
Neither is a tool, so the model cannot propose either.
(INV-10, THR-28)

### REQ-SEC-016 The daemon's transport · T
The daemon shall be reached only through a Unix domain socket of mode 0600 in a directory of mode 0700 owned by the user, both checked by both ends, or on Windows a named pipe created as its first instance whose DACL admits the user's SID alone;
no TCP, no port.
The identity check is mutual: the daemon refuses every peer of another uid, and the client sends nothing to a daemon of another user.
The daemon refuses every request from a process of its own tree (a session it made), recording the refusal.
A client and a daemon of different runtime versions refuse each other through a hello whose shape, and the `stop` request, never change.
The daemon resolves its configuration and `env:` references at its start;
a client whose configuration or secret values differ (compared by hash, a secret under a salt, never sent) is refused state-changing requests, naming `mimlys daemon restart`.
The session's pid is the peer's, as the system reports it, never the client's claim; a peer whose pid the system does not report is refused.
([RFC 014](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/014-local-daemon.md))

---

## 18. Privacy and secrets

### REQ-PRIV-001 Minimization · T
Only the task's workspace and the results of the tools the task was granted can enter observations: what a built-in tool, a script or a module reads in the workspace, the result of a tool server, and the output of a host tool, which reads the workspace and the read paths its declaration names (external design §13.5).
`host_read` and `host_write` grants are reserved and refused (REQ-CAP-002), so no granted host path enters an observation.
The goal and the user's answers are the user's own text.

### REQ-PRIV-002 Secret patterns and redaction · T
LIM-W5 patterns shall be excluded from materialization and reading by default; configured secret values shall be redacted as `[redacted:<name>]` in observations and logs.
(THR-16)

### REQ-PRIV-003 Environment · T
Child processes shall start with an explicit allow-listed environment;
the sandbox environment is empty;
secrets for backends and servers are given by reference (`env:` or `file:`) and never inline;
an MCP server receives in its environment only the secrets its own `env_secrets` declares;
a test asserts that no configured secret is visible inside a tool.
(THR-24)

### REQ-PRIV-004 Logs · T
See REQ-OBS-004.

### REQ-PRIV-005 Disclosure · I
The documentation shall state what leaves the host: prompts to the backend (and whether it is local), tool arguments to external servers, the download of the pinned interpreter module, whose address `init` or `interpreters install` names before it starts, and nothing else.

### REQ-PRIV-006 Retention · T
See REQ-PERS-010.

---

## 19. Model backend

### REQ-MDL-001 Backend SPI · T
`ModelBackend` shall offer `generate(request, cancellation) → bytes | error`, where the request carries messages, the decision schema and limits, and the cancellation ends the request;
it shall describe itself (kind, model, locality), report usage and cache information when it has them, and say the decision transport in force (REQ-MDL-009).

### REQ-MDL-002 Fake backend · T
A fake backend that returns scripted responses from a file shall ship with the runtime and be used by tests and replay.

### REQ-MDL-003 OpenAI-compatible adapter · T, D
The adapter shall use chat completions with `response_format` of type JSON schema when enabled, `max_tokens` LIM-M2, deadline LIM-M1, cancellation by closing the connection, and at most LIM-M3 transport retries of the identical request.
Backend failure shall yield `backend_unavailable` and, after retries, a halt; never a fabricated decision.
Demonstrated against llama-server and Ollama.

### REQ-MDL-004 Structured output modes · T
`structured_output` shall be `auto`, `schema` or `none`; in every mode the runtime parses the text strictly (REQ-DEC-003).
It applies to the `envelope` decision transport only (REQ-MDL-009).

### REQ-MDL-005 Locality · T
See REQ-SEC-010.

### REQ-MDL-006 Usage metrics · T
Prompt and completion tokens and cache hits shall be recorded when reported.

### REQ-MDL-007 Output is untrusted text · T
Backend output is bytes, untrusted until validated; it is bounded while being read (REQ-SEC-009).

### REQ-MDL-008 No model inside the core · I
The core shall call a model only for the step decision.

### REQ-MDL-009 Decision transport · T
`decision_transport` shall be `auto`, `tool_calls` or `envelope` (default `auto`).
With `tool_calls`, every pinned tool is offered as one function whose parameters are a JSON schema generated deterministically from its pinned descriptor, and the four other decision kinds as the reserved functions `plan`, `ask_user`, `complete` and `give_up`;
a tool whose function name is invalid or collides (every tool of a collision) is unavailable in this transport with the reason, computed from the pinned list at each step once the transport is known: the model is told through the `tool_unavailable` feedback and `status` lists it with the same reason.
`auto` resolves at the probe: `tool_calls` when the engine accepts `tools`, else `envelope` with the reason;
a configured `tool_calls` that the engine refuses is `backend_unavailable` with that reason, never a silent fallback.
`status` shows the transport in force.
([RFC 012](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/012-decisions-as-native-tool-calls.md))

### REQ-MDL-010 Several backends · T
`status` shall probe every configured backend at once within LIM-M4 and show, per backend, reachable, model listed, resident (`unknown` where the engine does not say), transport, context and the last fitness probe with its date.
`run --effort <level>` whose backend is unreachable is refused with the reason;
a task whose backend is no longer configured is refused at its start, naming the configured ones, never moved to another;
a task whose backend's model changed under the same name goes on with a notice at its start;
the first step decided by the new model records `task.model_changed`, and every follower says the notice from it, once per command ([RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 4).
([RFC 015](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/015-adaptive-effort.md))

### REQ-MDL-011 Fitness probe · T
`mimlys model probe [<backend>]` shall run one scripted mini-task against the real model in a runtime-created scope under the data directory, with the built-in read and write tools only (no host tool, no server, no network),
within LIM-E2 steps and LIM-E3, through the engine gate, and record `acts` (completed, the file verified by the runtime), `incomplete` (it proposed an action, accepted or rejected, but did not complete and verify within the bounds),
`plans_only` (it never proposed an action) or `no_structured_call` (every reply `malformed`), with how it ended (`not_finished`, `not_verified`, `asked_user`, `gave_up`) for the two classes that did not act to the end, the step count, the model time per step and the date, in a file under the data directory;
an engine that cannot be reached is said and not recorded, so the last measurement stays (`status` shows the reachability itself);
without a name it probes the local backends only, and a remote backend only when named and allowed, saying that a fixed mini-task and nothing of the user's is sent.
Its tools take no admission slot (REQ-SCHED-006), and it writes no event into the history of the user's tasks: its own task, with every record and event of it, and its scope are deleted when it ends.
It never touches a user's project, and it never promotes (promotion is the user's command, REQ-SEC-015).
Embedded, it is refused while another process holds the store, naming it;
under a daemon it runs through the daemon, and is refused only while a task runs there (`conflict`, naming that task, as a second running task is refused, LIM-X1; external design §19.5).
([RFC 015](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/015-adaptive-effort.md))

---

## 20. MCP client

### REQ-MCP-001 Servers as children · T
MCP servers are configured by the administrator and spawned over stdio with an allow-listed environment and secrets by reference;
they are terminated at runtime exit by closing their standard input and, after LIM-O16 (per server `shutdown_ms`), killing their process group;
restarts are bounded by LIM-X3;
startup by LIM-O6.
A message the server writes on its standard output is read up to LIM-I22 bytes and never held whole past it: the server is then stopped as a server that ended, with the reason in the log.

### REQ-MCP-002 Discovery and pinning · T
Tool definitions shall be listed at task start, hashed and pinned on the task.
The pins hold in every process the task runs in: what the model is shown, and what a call is checked against, is the task's pin, never what a server lists when the task is next opened.
A changed definition shall make the tool unavailable for that task until a new task pins it, with the event `tool.unpinned` written once per tool and task, however many processes the task runs in;
the change is detected at the next step boundary and named to the model, and a call compares the definition again ([RFC 009](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/009-mcp-client-and-tool-pinning.md) §7; external design §11.1).
(THR-25)

### REQ-MCP-003 Definition import · T
Descriptions shall be sanitized (REQ-CTX-008) and bounded by LIM-I2; schemas above LIM-I3 parameters or LIM-I4 depth make the tool unavailable with a reason; annotations are recorded and never trusted.
(THR-25, THR-26)

### REQ-MCP-004 Effect declaration · T
The administrator declares, per external tool, the effect, `idempotent`, destination arguments and deadline (`reversible` is always false for external effects, [RFC 003](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/003-effects-grants-and-approvals.md)).
An undeclared tool is `external_write`, non-idempotent.
A declaration admits the tool to the ceiling ([RFC 009](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/009-mcp-client-and-tool-pinning.md) §4).

### REQ-MCP-005 Destination validation · T
Destination arguments shall be validated against the task's `network` grants (scheme, domain, port) before every call, including the call the model proposes after a `redirected` result: the runtime never follows or reads a redirect itself;
a destination is a string, and any other value is refused;
a destination whose parse does not serialize back to the same text, or that holds user information, is refused.
Only `https` destinations are admitted.
An `http` destination is refused with the reason `scheme_not_https`, whose hint says to propose its `https` form (rypsok reads an `http` URL over `https` by default).

### REQ-MCP-006 Results · T
Structured content is validated against the declared output schema;
`isError` becomes the cause `tool_error`;
content is bounded, each string and the result as a whole, and labelled external;
a cut keeps the result valid JSON and is said once per kind in the observation.

### REQ-MCP-007 Cancellation · T
`notifications/cancelled` shall be sent and the call abandoned within LIM-O2.

### REQ-MCP-008 Deadlines · T
Per-tool deadlines default to LIM-O5 and are never below a server-declared maximum when one is configured.

### REQ-MCP-009 Visibility · T
Only tools with a `tool` grant are visible; `engine_status` of rypsok is not granted by default.

### REQ-MCP-010 No MCP server surface · I
mimlys exposes no MCP server (DR-004).
(REQ-SEC-007)

---

## 21. Operator interface: configuration and CLI

### REQ-CFG-001 Configuration file · T
All settings come from one TOML file located by `--config`, `MIMLYS_CONFIG` or the platform default, carrying `config_version`.
Unknown keys and invalid values shall stop the process at startup with exit code 1 naming the key.
`mimlys check` validates and exits.

### REQ-CFG-002 Defaults · T
Every default is the value of the limits register.
A process with no file has the fake backend, without a script, and the `workspace` profile:
`check` and `status` run (`status` says `ready: no` and names `mimlys init`), and a command that starts a task is refused `invalid_request`, because no model is configured.

### REQ-CFG-003 Secrets by reference · T
Credentials are given as `env:NAME` or `file:PATH`; an inline secret shall be refused at startup.

### REQ-CFG-004 Policy · T
The policy section defines profiles, the ceiling, approval rules, exclusions and recovery options; it is validated at startup and hashed (REQ-CAP-010).

### REQ-CFG-005 No hot reload · I
Configuration changes apply at restart.

### REQ-CFG-006 Message catalog · I
All user-facing messages live in one catalog so that other languages can be added without redesign.

### REQ-CFG-007 Effort and backends configuration · T
`[effort.<level>]` and `[backends.<name>]` shall be configuration sections, `config_version` 2.
Each backend passes REQ-SEC-010 on its own;
every level's backend is local, or every level's backend has one remote endpoint (scheme, host and port);
entries on one endpoint agree on `max_in_flight`;
a level that names no backend runs on `default`, and `check` refuses a level that sets a key but names no backend when there is no `default`.
A version-1 file is refused, naming the two edits that convert it (`config_version = 2`, `[backend]` renamed `[backends.default]`).
A version-2 file with `[backend]` is refused naming the form it needs.
([RFC 015](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/015-adaptive-effort.md); [RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 7)

### REQ-CLI-001 Commands · T
The `mimlys` binary shall offer the commands of [the command line](../reference/cli.md) (external design §19.2) with the exit codes 0 (success), 1 (runtime or configuration error) and 2 (usage error), which are covered.
A defect of mimlys's own ends the process with 101, which is not covered (external design §20.1);
the one exception is an ending held up for five seconds, which is aborted (by `SIGABRT` on Linux and macOS), so the code is not 101.

### REQ-CLI-002 Approval prompt · T
The approval prompt shall use a fixed template, show the rendered request of REQ-APR-002, and offer approve, reject, reject and halt, grant, and view (every argument in full).

### REQ-CLI-003 Follow mode · T
`mimlys run` shall create a task, show events as they happen and prompt when the task waits for the user.

### REQ-CLI-004 Output · T
Human-readable output by default; `--json` for every command with stable field names that are part of the contract.

### REQ-CLI-005 Shutdown · T
A stop signal (Ctrl-C; on Unix SIGTERM; and, where the process drives the task, SIGHUP on Unix and the console's close on Windows) shall pause running tasks (at a prompt, where nothing runs, it leaves the task waiting and the process exits 0): no new step begins, the step in flight starts no new action, and the task pauses when what is in flight has finished;
a second signal cancels them;
the process exits within LIM-O1 (the worker is terminated when the process owns it; a client of a daemon leaves the daemon's worker to the daemon, and listens for neither the hangup nor the console's close, so closing its terminal ends it and the task goes on in the daemon).
One exception, said to the user: while an action that cannot be undone is in flight (its outcome after an interruption would be unknown: an external write, a host write, an external read that is not idempotent), the first signal does not interrupt it;
the process says that it waits for that action and why, in words for its effect, and the wait is bounded by the action's own deadline.
A second signal then interrupts it anyway: the action's outcome is recorded as unknown and the task halts `unknown_outcome` with the action listed, never `cancelled` as if nothing had happened.
The first signal's line says whether the task pauses now, no step being in flight, or when the step in flight has finished;
every command that sends a request listens while it is in flight, and a second signal then ends the command with exit 1 and, under `--json`, the error document of kind `interrupted` whose `detail.request` names the request, never its content ([RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 3).
A command that sends one request after another (`task prune`) sends none after the first signal, and ends with exit 1 and the kind `interrupted` with no `detail.request`.

### REQ-CLI-006 Tier display · T
`mimlys status` shall show the tier and every clause the platform cannot enforce.

### REQ-CLI-007 Storage and operation pages · I
The book shall have a page on storage (what lives where, reflinks per filesystem, what grows, how to reclaim) and a section on several projects and jobs (one store per user; how several runtimes behave; every reason a task waits: another task in a daemon's line, a free slot, the model server, a store that another process holds, and you), with tested examples.
([RFC 013](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/013-operation-on-one-machine.md))

### REQ-CLI-008 Daemon lifecycle · T
`mimlys daemon start | stop | restart | status` shall exist.
`start` detaches and returns when the daemon answers, `--foreground` keeps it attached.
Without a daemon a client runs embedded.
`stop` pauses running tasks at their boundary (an execution within LIM-O2), lists them, and resumes none; `restart` resumes exactly the tasks its stop paused.
A daemon with no client and no task running, queued or waiting for the user exits after LIM-O13.
A client finding a dead daemon's socket (refused, or not answered within LIM-O14, with the store's lock free) says `daemon not running` once and runs embedded;
the socket is removed only by a process that holds the store's lock.
`stop` reports a stop only when the store's lock is free.
([RFC 014](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/014-local-daemon.md))

### REQ-CLI-009 Output to a closed pipe · T
A command whose standard output is closed by its reader (`mimlys events <task> | head`) shall end quietly with the exit code its work earned, never a panic or a broken-pipe message.

### REQ-CLI-010 Readiness and the first run · T
`mimlys status` shall open with whether a task can run now (`ready: yes`, or `ready: no (<why>)`) and one next step, in text and in `--json` (`ready`, `reason`, `next`; external design §19.2).
A command that finds no configuration file shall name the path it looked at.
Every error a person can fix shall carry a kind other than `internal` (external design §18; CLR-13): a setting to give or fix is `invalid_request`, a component that does not answer is `unavailable`.
`--help` shall be true on every platform.
([RFC 018](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/018-the-first-hour.md))

### REQ-CLI-011 The demonstration · T
`mimlys demo` shall show a task end to end (a plan, a read, an approval of a write, completion, a patch and a promotion) without a model, an interpreter or the network, in a store and a sample project of its own under the data directory, never touching the user's project, tasks or configuration, and shall remove what it made unless asked to keep it.
([RFC 018](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/018-the-first-hour.md))

### REQ-CLI-012 The first configuration · T
`mimlys init` shall write a commented configuration at the platform's path, or the one given, and shall never overwrite or edit an existing file.
It looks for a model engine only on loopback and only when the person agrees, never downloads a model, and ends with the fitness probe's honest result.
([RFC 018](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/018-the-first-hour.md))

---

## 22. Platforms and engineering

### REQ-PLAT-001 Rust · I
Rust, edition 2024, minimum version 1.97: the floor the project builds and tests (the `msrv` job), which does not move;
the dependencies need 1.95 (Wasmtime 48).
The workspace is published as a whole.

### REQ-PLAT-002 Platforms · T
Releases shall build and pass tests on Linux (x86_64, aarch64), Windows (x86_64) and macOS (aarch64). macOS x86_64 shall build and pass the unit and integration tests under Rosetta 2 on the arm64 runner;
the confinement behaviour of Intel hardware is not tested and is stated as such.
(the reason: the Intel runner images end in 2027)

### REQ-PLAT-003 Tier per platform · T
The core tier is available on every supported platform; the full tier on each platform with a confinement backend (REQ-CONF-005): Linux, Windows and macOS.

### REQ-PLAT-004 Filesystem semantics · T
Case-insensitive filesystems, Windows path rules, symbolic-link privileges, reflink absence and file locking shall be handled per the external design and tested on each platform.

### REQ-ENG-001 Unsafe code · T
`unsafe` is forbidden in every crate except the confinement modules of `mimlys-exec` and its module for the daemon's transport on Windows (REQ-CONF-010), where it is denied by default and allowed per justified module.

### REQ-ENG-002 CI gate · T
See REQ-TEST-014.

### REQ-ENG-003 Test layout · I
Tests live beside their module as `src/<mod>/tests.rs`, and integration tests in a crate's `tests/` directory (project rules).
A small module's may be written inline, as a `#[cfg(test)] mod tests { … }` at the end of its file; the check that lists the requirements no test names reads all three places.

### REQ-ENG-004 Panic policy · T
Release builds unwind (no `panic = "abort"`), because a containment needs it:
a panic in an adapter, in one execution of the worker or in one daemon request is contained, a panic inside a write to the store is rolled back as it unwinds, and a panic anywhere else ends the process at once (external design §20.1; [RFC 020](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/020-current-dependencies-and-the-panic-rule.md)).
The worker is a separate process.

### REQ-ENG-005 Typed boundaries · I
Every external structure (decision, configuration, MCP message, IPC message) is an explicit type validated at deserialization.

### REQ-ENG-006 Documentation · I
Documentation is an mdbook under `docs/`; the README follows the project rules; every contract change appears in `CHANGELOG.md`.

### REQ-ENG-007 Release archives · T
Each release tag shall have ready-made archives for the platforms CI tests, built by a workflow from a signed tag, each archive smoke-tested on the runner that built it, attested, and listed in `SHA256SUMS`.
The workflow shall refuse a tag not signed by the pinned release key, hold no secret but its token, and run without publishing on every pull request that changes it.
([RFC 018](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/018-the-first-hour.md) decision 7; external design §22.1)

### REQ-ENG-008 The published book · T
The book shall be published as one site: at its root the book of the latest release, at `/dev/` the book of `main` under a banner, every page naming its version, rebuilt on every push to `main` and at every published release.
The book's workflow meets this structurally: it checks the built site, and its tests under `scripts/book/` show each refusal (`scripts/req-test-map.txt`).
([RFC 018](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/018-the-first-hour.md) decision 8; external design §22.2)

### REQ-ENG-009 Tested blocks · T
Every command block in the book shall be run in CI on the platforms it is written for, or carry a reason from a fixed set why it is not;
a block with neither, or a Unix block that is neither run in both shells nor followed by its PowerShell twin, shall fail CI.
A command that is the same in both shells shall be shown once, and twins that differ shall each be labelled with their platform, so that a reader never sees one command twice or has to guess which block is theirs.
**There is one way to mark a block and one runner, and every leaf command of the program shall be run by a `tested` block on Linux and macOS and on Windows**, but a command named with its reason (one that needs a model engine, run by the model job);
a command without one shall fail CI.
([RFC 018](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/018-the-first-hour.md) decision 8; [RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 5; external design §22.3)

### REQ-ENG-010 Contributions · T
A contribution shall be accepted under the Developer Certificate of Origin, with no CLA, Apache-2.0 inbound and outbound.
Every commit of a pull request shall carry a `Signed-off-by:` trailer naming its author, checked in CI.
A vulnerability shall be reported privately through GitHub's private vulnerability reporting, and no project file shall give a personal address.
([RFC 018](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/018-the-first-hour.md) decision 9)

---

## 23. Testing

### REQ-TEST-001 Specification-derived tests · I
Every requirement marked `T` shall have at least one test that names it, or be met structurally for a stated reason (`scripts/req-test-map.txt`).

### REQ-TEST-002 Test doubles · T
A fake backend (REQ-MDL-002), a fake tool provider, a fake approval channel, an injectable clock and identifier source, and crash injection at every persistence point shall exist.

### REQ-TEST-003 State machines · T
Every legal transition of tasks, actions and approvals shall be tested, and every illegal one shall be refused.

### REQ-TEST-004 Decision parsing · T
Tests shall feed oversized, nested, duplicated-key, trailing-text, invisible-character and wrong-type decisions and verify the rejection code and that no execution occurred.

### REQ-TEST-005 Authorization and paths · T
Tests shall cover traversal, symbolic links, case folding, Windows path forms, reserved names, and shall verify that an out-of-scope path yields the same `denied` whether or not it exists.

### REQ-TEST-006 Approvals · T
Tests shall verify hash binding, grant-set binding, one-shot consumption, expiry, invalidation on revocation, and that rendered requests escape hostile strings.

### REQ-TEST-007 Crash recovery · T
Tests shall kill the runtime at every persistence point and verify resumption, the `unknown` disposition per effect, and that no non-reversible action is replayed.

### REQ-TEST-008 Sandbox · T
Tests shall verify each guard independently, filesystem and network denial, output limits, clock granularity, malformed modules, and that the worker's death does not end the runtime.

### REQ-TEST-009 Workspace · T
Tests shall verify snapshot and rollback by hash, symbolic links in both directions, promotion conflicts and backups, quotas, and exclusions.

### REQ-TEST-010 Context · T
Tests shall verify provenance delimiting, prefix stability across steps, and that compression keeps grants, halts, rejections and unresolved failures.

### REQ-TEST-011 Budgets and convergence · T
Tests shall verify every budget halt and the identical-decision rule.

### REQ-TEST-012 MCP client · T
Tests shall verify pinning, environment scrubbing, output-schema validation, cancellation, destination validation, hostile descriptions and undeclared-effect defaults against a local test server.

### REQ-TEST-013 Confinement · T
Per platform, tests shall verify each clause the probe reports as enforced, that an unenforceable clause makes host tools unavailable, and that the probe is honest (an injected failure is reported).

### REQ-TEST-014 CI gate · T
On every change, on Linux, Windows and macOS: formatting, lints as errors, tests, build;
and on Linux: the build and tests on the minimum Rust version (REQ-PLAT-001), the packaging dry-run of the workspace, dependency audit and license check, the `unsafe` rule, the core-dependency rule (REQ-ARCH-002), the RFC-directory invariants, documentation build and documentation cross-reference check,
the requirement-to-test map (REQ-TEST-001), the hidden-items rule (REQ-MAIN-001), the panic rule (REQ-ENG-004), the license files and the rules of the book's text.

### REQ-TEST-015 Privacy · T
Tests shall verify that no configured secret appears in prompts, observations, logs or a tool's environment.

### REQ-TEST-016 Determinism and replay · T
Tests shall replay recorded tasks through the fakes and verify identical transitions and events.

### REQ-TEST-017 Security regression corpus · T
The hostile corpus of REQ-SEC-013 (the tests whose documentation names it) shall run on every change.

### REQ-TEST-018 Formal proofs, kept narrow · T
A Verus proof shall be written only for a pure function whose property is a stated requirement or threat control.
Its specifications sit in the production file under `cfg_attr(verus_keep_ghost, …)` or `#[cfg(verus_keep_ghost)]` only, the checker reads that file itself (never a copy), and no published crate gains a dependency.
Each proof records the mutations that fail it, those that survive with what holds them instead, its run time and what it does not prove (`repository-guards.md`).
A CI job checks the proof with a pinned, hash-checked Verus and its named toolchain, and runs at least one recorded mutation that must fail;
the job runs on every change, and a red one blocks the landing by the maintainers' rule (no job is a required status check, [Landing and releasing](./releasing.md#landing-a-change)).
([RFC 016](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/016-formal-proofs-with-verus.md))

---

## 24. Maintainability and versioning

### REQ-MAIN-001 Contract versioning · I
The program follows semantic versioning over its external contract: the parts that the contract's page marks covered, and nothing else (external design §22, §22.6).
A change to a task state, decision field, tool name or schema, effect value, rejection code, event name, CLI command or JSON output field that is not an addition is a breaking change of that contract: announced in `CHANGELOG.md` and made only in a minor release (external design §22.6).
The six crates carry the program's version and depend on each other at exactly that version; their Rust items are not covered, and every public item is hidden from the documentation ([RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 8).

### REQ-MAIN-002 Independent schema versions · T
The decision schema, the action and observation schemas, the event schema, the configuration schema and the persistence schema shall carry independent versions;
each task records the decision-schema version it was made under (REQ-PERS-012).
Every versioned part, with its version, is listed on the contract's page (external design §22).

### REQ-MAIN-003 Adding a built-in tool · I
A new built-in tool requires its schema, effect, tests, documentation and a changelog entry, and nothing else changes.

### REQ-MAIN-004 Adding a confinement backend · I
A new backend requires passing REQ-TEST-013 on its platform and a probe entry; the contract does not change.

### REQ-MAIN-005 Documents in step · I
A release verifies that requirements, external design, limits, threat register, glossary and roadmap match the shipped behaviour (project rules, release deliverables).

### REQ-MAIN-006 Readers tolerate newer records · T
A command that reads the store shall show an event, a state, a wait kind or a reason it does not know (written by a newer release) by its name and its raw fields, marked as unknown to this release, and shall never fail a listing or a whole record because of it.
Input from outside the store (the configuration, the model, a tool) keeps refusing an unknown value.
A command that changes or runs a task shall refuse a task whose records hold such a word (kind `state`, naming the record, the field and the word); `task prune` and recovery leave it as it is (external design §22).

---

## 25. Deferred requirements

| ID | Deferred capability | Condition |
|---|---|---|
| DR-001 | Plan nodes with dependencies and parallel read-only steps | Own RFC |
| DR-002 | Authenticated client sessions beyond the operating system's user boundary (remote clients, other users) | Own RFC and a new trust model; daemon mode itself exists, one daemon per operating-system user and data directory over a local socket ([RFC 014](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/014-local-daemon.md); REQ-ARCH-009, REQ-PERS-014, REQ-SEC-016, REQ-SCHED-008, REQ-CLI-008) |
| DR-003 | Multi-user isolation | After DR-002 |
| DR-004 | An MCP server surface for mimlys | Own RFC; approval must stay unreachable by models |
| DR-005 | Model-based summarizer adapter, output untrusted | Own RFC |
| DR-006 | Built-in network adapter for the sandbox | Only if external tools prove insufficient |
| DR-007 | Compiled-language adapters inside the confined worker | Own RFC |
| DR-008 | GUI and additional languages | Own RFC; the message catalog (REQ-CFG-006) is where a language is added |
| DR-009 | Vector memory as a context adapter | Own RFC |
| DR-010 | Cryptographic audit integrity | Own RFC |
| DR-011 | Policy simulation before execution | Own RFC |
| DR-012 | Model-invocable rollback tool | Own RFC |
| DR-013 | Metrics export (OpenTelemetry) | Own RFC |
| DR-014 | Repair tooling for a damaged database | Own RFC |
| DR-015 | Windows aarch64 | When CI runners allow |
| DR-016 | Host-path reads by built-in tools under `host_read` grants (absolute paths under a granted root, canonicalized and authorized before existence like workspace paths) | Own RFC; the grant kind and the ceiling root exist, the interface refuses them until then |
| DR-017 | Host tools with declared write paths (`host_write` host tools, `host_write` grants) | Own RFC after DR-016; the worker's write set must name the paths before a declaration may promise them |

---

## 26. Acceptance per milestone

The acceptance of each milestone is on the page [Baseline and milestones](./milestones.md#acceptance-per-milestone).

---

## Appendix A — Disposition of the draft requirements

The disposition of the draft requirements is on the page [Baseline and milestones](./milestones.md#disposition-of-the-draft-requirements).
