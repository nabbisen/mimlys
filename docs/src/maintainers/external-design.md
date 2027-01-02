# mimlys — External Design

**Status:** a living document: it describes the latest release; what changed when is in the CHANGELOG.
First baseline 2026-10-02.
**Normative** for everything observable from outside: states, schemas, effects, rejections, tools, the control API, the CLI, the configuration, and the guarantees mimlys gives.
Internal structure appears only where a requirement demands it.
Every section names the requirements it satisfies; §24 lists every requirement with the section that satisfies it.

Numbers are cited from [Limits and Defaults](./limits-and-defaults.md), threats from the [Threat Register](./threat-register.md), terms from the [Glossary](./glossary.md), requirements from the [Requirements](./requirements.md).

---

## 1. System context

```text
                 User ──────────────┐            Administrator
                 (goals, approvals, │            (configuration, B9)
                  answers, grants)  │                    │
                                    ▼ B1                 ▼
   ┌─────────────────────────────────────────────────────────────────┐
   │  mimlys runtime (in the CLI's process, or a daemon's)           │
   │  tasks · steps · validation · grants · approvals · context      │
   │  persistence · recovery · events                                │
   └───┬──────────────┬───────────────┬───────────────┬──────────────┘
       │ B2           │ B3            │ B4            │ B6
       ▼              ▼               ▼               ▼
   model backend   built-in tools   worker ──B5──▶ OS   MCP servers
   (local HTTP     (capability      (sandbox,          (rypsok, …)
    or fake)        handles)         host tools)
       B7 ▼                         B8 ▼
   data directory: database,        project scope: materialized in,
   blobs, snapshots, workspaces     promoted out
```

Boundaries B1 to B9 are defined in requirements §3.
One runtime per data directory; one user; the model is a replaceable backend; tools are built in, served over MCP, or declared host tools.
In embedded mode the runtime lives in the process of the command; under a daemon it lives in the daemon, and B1 crosses the daemon's socket (§19.5).

### 1.1 What mimlys guarantees to the user

| Guarantee | Requirement |
|---|---|
| Nothing executes that was not validated against the schema, the task's grants and its budgets | REQ-ARCH-005, REQ-DEC-004 |
| Nothing touches the project scope except `promote` and `rollback --promotion` (which puts back what a promotion replaced); each asks first, and `promote` shows the diff | REQ-SEC-015, REQ-WS-007 |
| Model text never changes grants, budgets, policy or approvals, and never writes the approval screen | REQ-SEC-002, REQ-APR-002 |
| Every step, execution and model request is bounded; every cut is reported | P5, REQ-TOOL-008 |
| Every transition is durable; a crash never turns an unfinished action into a success, and never replays an irreversible one | REQ-PERS-003, REQ-PERS-007, REQ-PERS-008 |
| A failed write action is rolled back before the model sees its result | REQ-TOOL-010 |
| Generated code runs only in the sandbox with no network and no environment; host tools only under confinement | REQ-SBX-001, REQ-SBX-004, REQ-CONF-004 |
| What the installation can enforce is detected and shown, never assumed | REQ-CONF-003 |
| Every stop has a reason the user can read | REQ-TASK-007 |

### 1.2 What mimlys expects from the user and the administrator

| # | Expectation |
|---|---|
| 1 | Grant only what the task needs; prefer the `workspace` profile |
| 2 | Read the approval screen; the model's stated reason is labelled and untrusted |
| 3 | Review the diff before promoting |
| 4 | Keep secrets out of the project scope or in the excluded patterns |
| 5 | Run a local backend, or set `remote_backend_allowed` knowingly |
| 6 | Declare effects honestly for external tools; an undeclared tool is treated as destructive |
| 7 | Keep the toolchain paths declared for host tools minimal |

---

## 2. Actors and channels

| Actor | Channel | May do |
|---|---|---|
| User | Control API through the CLI | Create, pause, resume, cancel tasks; approve, reject, answer; grant and revoke within the ceiling; rollback; promote; read events, metrics, status |
| Administrator | Configuration file | Set the ceiling, profiles, exclusions, backends, servers, host tools, retention |
| Model | Decision schema only | Propose `act`, `plan`, `ask_user`, `complete`, `give_up` |
| Runtime | — | Everything else |

The model has no channel to any operation of the control API (REQ-SEC-007).

---

## 3. API tiers (REQ-ARCH-004)

| Tier | Consumers | Content |
|---|---|---|
| Control API | Clients | The verbs of §4 |
| Adapter SPI | Implementations | `ModelBackend` with `BackendDirectory`, `ToolProvider`, `WorkspaceProvider` with `WorkspaceRead` (the snapshot store of REQ-ARCH-001, with materialization, promotion, fork and deletion), `Persistence` with `PersistenceRead`, and `Admission` |
| Loop API | The CLI path, and an embedding | `run_step`, `run_until_wait`, with the same validation as the CLI path |

**The tiers are the boundaries of the design, not a promise in Rust.**
No Rust item of the six crates is covered by semantic versioning (§22.6); a later minor release may cover a tier once someone asks for it and its shape has settled.
**No `Executor` or `ApprovalChannel` trait exists**: execution is `ToolProvider::execute`, through which built-in, sandbox, host and MCP tools run, and the approval prompt is the host crate's `Interaction`.

The adapter SPI, informative shape:

```text
ModelBackend      describe() ; generate(request, cancel) -> text | error ; locality() ; last_usage() ; decision_transport() ; last_text_chars()
BackendDirectory  resolve(name) -> backend ; names()
ToolProvider      definitions() ; execute(authorized_action, context) -> execution_record ; imports() ; refresh_pins() ; drain_events()
Admission         admit(request, stop, changed) -> outcome
Persistence       record_…(transition with its events) ; append_event ; put_blob ; release
PersistenceRead   load_…(task) ; events_since ; metrics ; get_blob
WorkspaceRead     manifest ; promotion_plan ; promotion_revert_plan ; tree_bytes
WorkspaceProvider materialize ; open ; tools ; snapshot ; seal ; restore ; materialize_from ; promote_backup ; promote_apply ; revert_promotion ; delete_files
```

`execute` accepts only `AuthorizedAction` values that the validator constructs (REQ-ARCH-005).

---

## 4. Control API

| Verb | Valid when | Effect | Requirement |
|---|---|---|---|
| `create_task` | — | Creates the task in `created`, materializes the workspace | REQ-TASK-001 |
| `get_task` | any | Returns the task with its current step, pending item, counters, plan, grants | — |
| `list_tasks` | — | Returns tasks with state, goal, timestamps | — |
| `resume_task` | `created`, `paused`, `halted` | → `running`; from a budget halt (`budget_steps`, `budget_deadline`) it may raise `steps` and move `deadline` later, within the ceiling, and nowhere else is an extension allowed; a resume that would halt again at the first boundary is refused | REQ-TASK-005 |
| `pause_task` | `running` | → `paused` at the next step boundary | REQ-TASK-005 |
| `cancel_task` | any non-terminal | → `cancelled` | REQ-TASK-006 |
| `approve_action` | `waiting_user` (approval, or a plan-first task's plan); it may name the request (`approval_id`) or the plan (`plan_version`) it answers, and is refused when that is no longer pending (§10.4) | Records the approval, with the user's optional note; the action starts, or the gate of plan first ends; → `running` | REQ-APR-007, REQ-TASK-015 |
| `reject_action` | `waiting_user` (approval, or a plan-first task's plan); names what it answers as `approve_action` does (§10.4) | Records the rejection with note and `halt` flag; → `running` (for a plan: still gated, the model asked for another) or `halted` | REQ-APR-007, REQ-TASK-015 |
| `answer_question` | `waiting_user` (question) | Records the answer; → `running` | REQ-APR-010 |
| `grant_capability` | any non-terminal | Issues a grant within the ceiling | REQ-CAP-004 |
| `revoke_capability` | any non-terminal | Revokes a grant | REQ-CAP-005 |
| `rollback_workspace` | not `running`, not `recovering` | Restores a snapshot | REQ-WS-006 |
| `promote_workspace` | not `running`, not `recovering` | Diff, confirm, backup, apply | REQ-WS-007 |
| `promotion_plan` | not `running`, not `recovering` | The diff and the conflicts a promotion would meet, without writing (`promote --patch`, `--summary`) | REQ-WS-007 |
| `revert_promotion` | not `running`, not `recovering` | Restores a promotion's targets from its backup snapshot (`rollback --promotion`) | REQ-WS-007 |
| `delete_task` | terminal | Removes the task's workspace, snapshots, blobs and backups after showing the footprint; the audit stays unless asked | REQ-WS-012 |
| `get_events` | any | Ordered events since a position | REQ-OBS-002 |
| `get_metrics` | — | Derived metrics | REQ-OBS-003 |
| `get_runtime_status` | — | Version, backend, tier, probe results, running tasks, pending items | REQ-OBS-006 |
| `stop_at_boundary` | `running` | The first stop signal: no new action in the step in flight, and a pause at its boundary. Noted, and taken by the step | REQ-CLI-005 |
| `interrupt_step` | `running` | The watchdog's: the step in flight is interrupted, except an action that cannot be undone | REQ-CLI-005 |
| `stop_anyway` | `running` | The second stop signal: the step is interrupted, an action that cannot be undone included (its task halts `unknown_outcome`), and a task the step leaves `running` is cancelled | REQ-CLI-005, REQ-TASK-006 |
| `plan_effort`, `model_change`, `start_refusal`, `creation_forbidden` | — | Asks that change nothing: the level a creation would get, a model changed under its backend's name, and REQ-SEC-010's judgement of the profile and backend in force. They are the runtime's because they depend on what it was started with, which a client never sends | REQ-TASK-013, REQ-MDL-010, REQ-SEC-010 |

**Requests and responses.**
- **One handler.**
  The verbs that change something, the three stop signals and the four asks of the table are requests and responses, serializable and versioned with the runtime, handled in one place.
  Every client sends them: the CLI through an in-process transport in embedded mode, and through the daemon's socket in served mode (§19.5).
  No command calls the runtime's methods that change a task around it.
  The six reading verbs (`get_task`, `list_tasks`, `get_events`, `get_metrics`, `get_runtime_status`, `promotion_plan`) are answered by the runtime's read side, which changes nothing (REQ-PERS-013).
- **The driver and the follower.**
  The driver (the scheduler) runs the steps of the tasks it owns; a step is never run by a client.
  A client that follows a task reads its events, prompts the user, and sends the stop signals as requests (REQ-CLI-005):
  - the first asks the task to pause at its next boundary, its step starting no new action;
  - the second cancels it, which interrupts the step in flight (REQ-TASK-006).

  In embedded mode the driver lives as long as the command.
- **A step that fails answers every follower.**
  A step that fails for a fault (a missing workspace, a store that cannot be written), not for a rule that halts the task, leaves the task `running` in the store, as a crash does; the next start's recovery finds it.
  The driver keeps the failure for that task until a decision hands the task over again.
  Every follower of the task, waiting or attaching, is answered with it; none waits for a task that no step runs.
  Under a daemon such a task is **stalled** until the daemon's next start: `task show` and `task list` say so, with the failure, and `daemon stop` does not wait for it to pause ([the daemon's page](../running-as-a-daemon.md#a-stalled-task-holds-no-place)).
  An embedded command's failure ends the command, and the next command's recovery finds the task.
- **Steps of one task never overlap** (REQ-DEC-001).
  The runtime refuses a second step of a task whose step is in flight, as `conflict`, and refuses a step while a cancel of its task is in progress.
  An interruption request for a task that is unknown or ended is refused, and creates nothing.
- **A cancel waits for the step in flight** (REQ-TASK-006).
  It claims the task, so that no step begins, asks the step to stop, and waits for it to end, at most LIM-O19.
  Only then does it write.
  If the step has not ended by then, the cancel is refused `conflict`, the task is untouched, and the request stays so that the step ends `cancelled` when it can.
  The wait blocks its thread, and a cancel is never made from inside the step it waits for.
- **Every other state-changing request on a task whose step is in flight** takes effect at the step's end, and is never written over by it.
  No write is made to a task while its step holds it, except by the step itself.
  - **A pause** is noted at once and taken at the next boundary, as the stop signal's pause is.
    Its reply comes at once and says so.
  - **A grant or a revocation** waits for the step to end, then applies from a fresh read of the task.
    Its client says, while it waits, that it waits for the step in flight.
  - Approvals, rejections and answers need `waiting_user`, which has no step in flight.
    A step that has just put the task in `waiting_user` (or another state that is not `running`) still holds it while it returns: a request that finds the task out of `running` and a step still holding it waits for that step to end, then applies from a fresh read.
    A request that finds the task `running` is refused as the state `running`.
  - **A request noted for a step** (a pause, a stop) has its outcome recorded when the step takes it, under its own id.
    A repeat before then is noted again, which changes nothing.

**The session and the request id.**
- **The session.**
  Every request carries it: the client process and its operating-system user.
  Under a daemon the session is verified, not claimed (§19.5).
- **The request id.**
  Every state-changing request carries a request id, made by the client.
  The id is recorded with the change it caused, in the same write.
  A request whose id is already recorded returns the recorded outcome and applies nothing again.
  - **Where it is recorded:** in the events the change writes, as the optional envelope field `request_id` (§17.1).
    It is not a table, because the store's schema does not change for it: a release refuses a schema newer than its own, and a new one would close the way back to an earlier release.
  - **The recorded outcome** is what the request did, as its events say.
    A repeat is answered with it, and never as a new error for a change that took effect:
    - **applied:** a success, as the first answer was: the task as it is now for a verb that returns one;
      otherwise the recorded event of the change (a grant's `grant.issued`, a snapshot, a promotion), so that the client says what was done;
    - **failed after it wrote** (a promotion that failed while applying, `workspace.promotion_failed`, or one that stopped before its apply was recorded): the recorded failure, never "applied", **with the kind and the detail it had the first time** (`conflict` stays `conflict`, its paths included).
      The failure's event records them as the optional fields `error_kind` and `error_detail`.
      A kind this release does not know (a newer release's) is answered `internal`, naming the word;
    - **refused:** nothing was written, so a repeat is answered afresh;
    - **a deletion whose task is gone:** "the task is gone", not `not_found`, when the request's id is known to the client as the one it sent;
    - **a request whose task was deleted since** (a grant, then the task deleted, then the repeat): the request was applied earlier and the task is gone, said as such, from its events while they are kept.
      After `delete --audit` nothing of the task is known, and the answer is `not_found`;
    - **a repeated creation** finds its task while the task's record stays, deleted or not (a default deletion keeps it), and is answered with that task.
      Only after `delete --audit` does a repeat make a new task.
      It takes a creation, an end and a deletion between a request and its repeat, which follows a reconnection at once, and [the daemon's page](../running-as-a-daemon.md#repeats) says so.
- **A repeated request** is the client's own, with its own id, after a broken connection.
  It is answered with what the store recorded of the request, when a daemon answers.
  When no daemon does, the client says what it is certain of: `not_sent`, that nothing of the request left, or `answer_lost`, that the request may have taken effect and which command shows it (§19.5).

---

## 5. Task state machine (REQ-TASK-002)

```text
created ──▶ running ──▶ completed | failed | cancelled        terminal, immutable
              │  ▲
              │  ├── waiting_user     an approval, a question or a plan (plan first) is pending
              │  ├── paused           the user paused it
              │  └── halted           the runtime stopped it, with halt_reason
              └── recovering          found running at startup; resolves to halted or running
```

### 5.1 Transitions

| From | To | Trigger | Actor |
|---|---|---|---|
| `created` | `running` | `resume_task` (the CLI does this at creation unless `--hold`) | user |
| `created` | `cancelled` | `cancel_task` | user |
| `running` | `waiting_user` | an action needs approval; an `ask_user` decision; the first `plan` of a task created with `--plan-first` (`wait_kind: plan`) | runtime |
| `running` | `paused` | `pause_task`, at the next step boundary | user |
| `running` | `halted` | a halt reason of §5.2 | runtime |
| `running` | `completed` | `complete` decision, check passed or absent | runtime |
| `running` | `failed` | `give_up` decision | runtime |
| `running` | `cancelled` | `cancel_task` | user |
| `waiting_user` | `running` | `approve_action` (an action, or a plan: the task may now act); `reject_action` without halt (for a plan: the model is asked for another, and the task stays gated); `answer_question` | user |
| `waiting_user` | `halted` | `reject_action` with halt; the expiry of the pending item (LIM-A1: this release sets none, so a wait for you does not expire) | user, runtime |
| `waiting_user` | `cancelled` | `cancel_task` | user |
| `paused` | `running` | `resume_task` | user |
| `paused` | `cancelled` | `cancel_task` | user |
| `halted` | `running` | `resume_task` | user |
| `halted` | `cancelled` | `cancel_task` | user |
| `running` | `recovering` | runtime start | runtime |
| `recovering` | `halted` | disposition of §16.3 (default) | runtime |
| `recovering` | `running` | `recovery.auto_resume`, a disposition that restored the snapshot or needed nothing restored (`clean` or `rolled_back`), and a daemon's start (an embedded command's recovery halts the task `recovered`, §19) | runtime |
| `recovering` | `cancelled` | `cancel_task` | user |

**Plan first (REQ-TASK-015).**
A task created with `--plan-first` (`task.created` records `plan_first: true`) is gated until the user approves a plan ([what the user sees](../how-a-task-runs.md#plan-first-you-approve-the-plan-before-anything-acts)):
- **Before the plan:**
  - an `act` or a `complete` is rejected `state{reason: plan_required}`, which counts toward LIM-T2;
  - `ask_user` and `give_up` act on nothing and are allowed.
- **Its first `plan`** is recorded as a plan version (REQ-DEC-011), and the task waits as `waiting_user{wait_kind: plan}` (`pending: plan{version}`), with nothing acted.
- **`approve [--note TEXT]`** ends the gate.
- **`reject --note TEXT`** keeps it: the step of the plan ends `approval_rejected`, and the model is asked again, with the note as its `rejection_note` segment, as for an action.
- **`reject --halt` and `task cancel`** act as for an approval, and so does the expiry of a pending item, which this release does not set (LIM-A1).
- **After the gate:** only the first approved plan is gated.
  Later plans are recorded and shown, never gated, and a fork is gated only when it is created with `--plan-first` itself.
- **The goal is never rewritten.**
  An approval's note reaches the model as a labelled `user` segment (`kind: approval_note`), bounded as a rejection's note is (LIM-D2, 500 characters).

`waiting_user`, `paused`, `halted` and `created` keep their state across a restart.
A pause requested during a step is noted at once, and written as `task.pause_requested` when the step ends, which it does in full: nothing in flight is cancelled by a pause.

A terminal task holds no worker, backend, lock or scheduler resource (REQ-SCHED-005).

### 5.2 Halt reasons (REQ-TASK-007)

`budget_steps`, `budget_rejections`, `budget_failures`, `budget_deadline`, `convergence`, `approval_rejected`, `approval_expired`, `question_expired`, `recovered`, `unknown_outcome`, `workspace_quota`, `workspace_unreadable`, `definitions_too_large`, `backend_unavailable`, `tool_unavailable`, `policy`.
`approval_expired` and `question_expired` are covered words that this release produces nowhere: it gives no expiry to a wait for you (LIM-A1).
A halt `policy` carries `halt_detail` naming the rule that stopped the task, `remote_backend_forbidden` (with the backend and the profile), `profile_not_in_policy` (with the profile: the configuration does not have the task's profile, so its step sent nothing, §10.1) or the completion check's refusal;
a halt `backend_unavailable` of a task whose backend is not configured carries `backend_not_configured`, and of one whose backend cannot be made `backend_unusable` with the reason (§19.4), in the task's view and in its state change, so that a script can tell the causes apart as the text line does.

### 5.3 Terminal fields

| State | Field | Values |
|---|---|---|
| `completed` | `completion` | `verified` (the completion check passed), `asserted` (no check configured) |
| `failed` | `failure_reason` | `model_gave_up` (with the model's `reason`); `unrecoverable` (with detail) and `workspace_lost` are covered words that this release never sends: a fault leaves the task `running` (§4) |
| `cancelled` | none | the session that cancelled is the `actor` of the `task.state_changed` event (§17.1) |

### 5.4 Fork (REQ-TASK-004)

`create_task{from_task, from_snapshot?}` creates a new task from a snapshot of a terminal or halted task; the source is untouched.
A halted source still holds its scope (§5.1, REQ-TASK-012), so a fork onto an overlapping scope is a `conflict` whose detail names the source and both remedies: `--scope` elsewhere, or `mimlys task cancel <source>` first.
**Any task that holds an overlapping scope is refused the same way**: the refusal names the task that holds it, says its state in words (running, paused, waiting for you), and names the ways on for that state: resume a paused task, answer a task that waits for you as `task show` says, or cancel any of them ([the page of the message](../when-something-goes-wrong.md#holds-an-overlapping-scope)).
The kind is said once: `error (conflict): …`, never `conflict: conflict:`.

---

## 6. Steps and decisions

### 6.1 Step phases (REQ-DEC-001)

`assemble → decide → validate → wait? → execute → observe → evaluate`.
A step record holds the phase, the decision hash, the rejection code or action id, the observation id, and the step outcome: `continued`, `rejected`, `waited`, `completed`, `failed`, `halted`, `paused`, `cancelled`.

A task runs one step at a time, and one execution at a time (REQ-SCHED-002).

### 6.2 Decision schema (REQ-DEC-002), version 1

The model returns exactly one JSON object.

| `decision` | Fields | Constraints |
|---|---|---|
| `act` | `tool` (string), `arguments` (object), `reason` (string, optional) | `tool` visible to the task; `arguments` per the tool's input schema; `reason` ≤ LIM-D2 |
| `plan` | `steps` (array of strings) | ≤ LIM-D3 items and characters |
| `ask_user` | `question` (string) | ≤ LIM-D4 |
| `complete` | `summary` (string) | ≤ LIM-D4 |
| `give_up` | `reason` (string) | ≤ LIM-D2 |

Examples:

```json
{"decision": "act", "tool": "read_file", "arguments": {"path": "src/lib.rs"}, "reason": "inspect the failing function"}
{"decision": "act", "tool": "run_script", "arguments": {"language": "javascript", "source": "console.log(1+1)", "mode": "read_only"}}
{"decision": "plan", "steps": ["read the failing test", "fix the off-by-one in sum()", "run the tests"]}
{"decision": "ask_user", "question": "Should sum() return 0 or null for an empty list?"}
{"decision": "complete", "summary": "Fixed sum() for empty input; the test passes."}
{"decision": "give_up", "reason": "The test needs a network service that is not available."}
```

Unknown fields are refused.
The whole object is bounded by LIM-D1.
In the `tool_calls` transport (§15.4) the object is made from the reply's one structured call: a tool's function gives `{"decision": "act", "tool", "arguments"}`, with no `reason` (a native `act` carries none), and a reserved function gives its own decision with its arguments as the fields.
The bytes so made pass stage 1 on, and nothing is repaired.
`reason` is the model's text: shown separately on approval screens, never used by the runtime for any decision.

### 6.3 Validation order (REQ-DEC-004)

| # | Stage | Rejection on failure |
|---|---|---|
| 1 | Task is `running` (else `not_running`), no pending user item | `state` |
| 2 | Size ≤ LIM-D1; exactly one JSON object; no duplicate keys | `malformed` |
| 3 | Decision schema (fields, types, enumerations, bounds) | `schema` |
| 4 | Tool visible through a grant | `unknown_tool` |
| 5 | Arguments against the tool's input schema | `schema` |
| 6 | Canonicalization: paths lexically normalized against the workspace root, NFC, case per filesystem; invalid names refused | `invalid_argument` |
| 7 | Authorization: paths inside the workspace and not excluded (an absolute path or a `..` escape is `path_outside_workspace`, identically whether or not it exists); destination arguments covered by a `network` grant; a host tool granted and its arguments within its declaration (§13.5). What a profile allows reaches this stage as the grants issued from it (§9.2); the profile has no effect rule of its own here, and its part in approval is stage 9's | `denied` |
| 8 | Semantic bounds: membership of an enumeration, string lengths, numeric ranges, pattern validity, size of `content` ≤ LIM-W3 (`detail` carries `allowed`, `min` or `max`) | `invalid_argument` |
| 9 | Effect, `reversible`, `idempotent` and the approval requirement derived (§7.2) | — |
| 10 | Budget reservation: the deadline, and the workspace quota for a write (the step budget halts at the step boundary, §6.5; the executions of an action, LIM-T3, bound its retries, §7.1) | `budget` |
| 11 | Approval or question: the task waits; a rejection yields `approval_rejected`; an action whose arguments cannot all be named on the card within LIM-I6 is refused here, before anything is recorded | `approval_rejected`, or `denied{arguments_do_not_fit}` |
| 12 | Execution through the executor; existence of paths established here | failure causes of §7.5 |

No path that an argument names is touched before stage 12 (the workspace's size for the quota is measured before stage 1 and reads no argument).
Stage 7 produces the same `denied` whether or not a path exists (REQ-DEC-007).
The gate of a plan-first task (§5.1) is decided once the decision has parsed, after stage 3 and before stage 4: an `act` or a `complete` is rejected `state{reason: plan_required}`; `plan`, `ask_user` and `give_up` act on nothing and pass.

### 6.4 Rejection vocabulary (REQ-DEC-008)

| Code | When | `detail` keys | Hint |
|---|---|---|---|
| `malformed` | Not exactly one JSON object; too large; duplicate keys | `problem` from `not_object`, `multiple_values`, `trailing_text`, `duplicate_key`, `too_large`; `limit` | Return exactly one JSON object with a `decision` field |
| `schema` | Missing or unknown field, wrong type, bad enumeration in a decision field (in a tool's argument it is `invalid_argument`) | `path`, `expected`, `allowed` | The field at `path` must be `expected` |
| `unknown_tool` | Tool not visible | `tool`, `visible_tools` | Use one of `visible_tools` |
| `invalid_argument` | Out of bounds or invalid | `path`, `min`, `max`, `allowed` | Change the argument at `path` |
| `denied` | Outside the workspace or grants; excluded path; destination not granted; arguments whose names cannot all be put to the user within LIM-I6; a host-tool argument outside its declaration | `reason` from `path_outside_workspace`, `path_excluded`, `grant_missing`, `destination_not_granted`, `scheme_not_https`, `destination_not_canonical`, `promote_not_allowed` (covered; no stage of this release produces it), `arguments_do_not_fit`, `argument_not_allowed`; `grant_kind`; for `argument_not_allowed` the `argument` position and `value`, or `max`; for `destination_not_canonical` the canonical form in `value` (bounded by LIM-I9 like every string of a detail) | One fixed hint per reason: a relative path; other files; ask for the missing grant (its kind in `grant_kind` when there is one); a granted domain; the `https` form of the URL; the declared literals and pattern; for `arguments_do_not_fit`, another tool or a question to the user |
| `state` | Decision not allowed now | `reason` from `not_running`, `pending_user_item`, `completion_check_running` (covered; no stage of this release produces it), `plan_required` (an `act` or a `complete` before the plan of a plan-first task is approved) | Wait for the pending item; for `plan_required`: state your plan first (decide `plan`) |
| `budget` | Would exceed a budget | `budget` from `deadline`, `workspace` | Finish or give up |
| `approval_rejected` | The user rejected the action, or the plan of a plan-first task | none: the user's note (optional) reaches the model as its own `user` segment (`rejection_note`), never inside runtime feedback | Choose another approach |

`promote_not_allowed` is a covered `denied` reason that no stage of this release produces: a promotion is the user's verb (REQ-WS-007) and no tool proposes one, so the word stays in the vocabulary and is never sent.
Hints are at most LIM-I5 characters and come from a fixed table; a `denied` hint is chosen by its `reason`, so the model is told what to change, never a generic sentence (CLR-5).
A hint names only keys its detail always carries.
In the `tool_calls` transport the hints of `malformed` and `unknown_tool` say to call exactly one of the provided functions, with its arguments as one JSON object, and that a call written into the text is not read.
The model reads a rejection as the feedback segment `{code, hint, detail}`: the detail's fixed keys above, each string and list bounded by LIM-I9.
The detail is stored with the step, so the request after a restart is the one the live run would have sent; a step stored without a detail has the code and its hint only.
A fork's history and a compressed step keep their fixed summaries (REQ-CTX-004).

### 6.5 Counters and convergence (REQ-DEC-010)

| Counter | Increments | Resets | Limit | Halt reason |
|---|---|---|---|---|
| `steps` | every step | never | LIM-T1 | `budget_steps` |
| `consecutive_rejections` | a rejected step | an accepted step | LIM-T2 | `budget_rejections` |
| `consecutive_failures` | a failed action | a succeeded action | LIM-T6 | `budget_failures` |
| `identical_decisions` | same decision hash as the previous step with an unchanged snapshot | any other decision | LIM-T4 | `convergence` |

---

## 7. Actions

### 7.1 Lifecycle (REQ-TASK-002)

```text
proposed ──▶ rejected
   │
   ├──▶ waiting_approval ──▶ rejected | authorized
   └──▶ authorized ──▶ running ──▶ succeeded | failed{cause} | cancelled | unknown
                  ▲                       │
                  └───────────────────────┘  failed{cause}: a runtime retry (§7.5), while executions < LIM-T3
```

`unknown` is terminal for the action; its task-level disposition is §16.3.
It says that what the action did is not known: the action was running when the runtime stopped, or it cannot be undone (§7.2: "After `unknown`" is halt `unknown_outcome`) and its execution was ended by the runtime rather than by the tool (§7.5: a deadline, a resource limit, a lost worker or connection, an interruption).
Action content is immutable from `proposed`.
A task cancellation also cancels an action that is `proposed`, `waiting_approval` or `authorized`, so that no action is left without a terminal status.

### 7.2 Effects (REQ-TOOL-002)

| Effect | Meaning | Approval | After `unknown` | Parallel (DR-001) |
|---|---|---|---|---|
| `none` | No side effect and no data read | no | re-execution permitted | yes |
| `workspace_read` | Reads inside the workspace | no | re-execution permitted | yes |
| `workspace_write` | Writes inside the workspace; reversible through the snapshots, which cover the whole workspace of the task: a write anywhere in it is undone by rollback, a path that LIM-W4 or LIM-W5 names (`target/`, `node_modules/`, secret patterns) included if the task made it there; those exclusions apply when the workspace is made and when it is promoted (§14) | no, unless the profile lists the tool | rollback to the pre-execution snapshot; re-execution permitted | no |
| `host_read` | Reads a granted host path | no | re-execution permitted | yes |
| `host_write` | Writes a granted host path; reversible only when the tool backs up first | yes, unless reversible | halt `unknown_outcome`: the runtime does not undo a host write, even one the tool backed up first, so a backup only spares the approval (reserved, DR-017) | no |
| `external_read` | Sends arguments to an external service, mutates nothing | no, unless the profile requires it | idempotent: re-execution permitted; else halt `unknown_outcome` | yes |
| `external_write` | Mutates something outside the host | always | halt `unknown_outcome` | no |

"Re-execution permitted" means the user, or `recovery.auto_resume`, may let the task continue; nothing re-executes by itself (REQ-PERS-008).
One function of the core derives approval, recovery and parallelism from the effect.

### 7.3 Action record

`action_id`, `task_id`, `step_id`, `tool`, `arguments` (canonical JSON), `action_hash`, `grant_set_hash`, `effect`, `reversible`, `idempotent`, `approval_required`, `approval_id?`, `snapshot_before?` (the snapshot taken before a write action runs, REQ-WS-004), `deadline_ms`, `status`, `executions` (count), `created_at`, `finished_at?`.

### 7.4 Execution record and termination (REQ-SBX-003)

`execution_id`, `action_id`, `attempt`, `started_at`, `ended_at`, `termination`, `exit_code?`, `snapshot_before?`, `snapshot_after?`, `stdout_blob?`, `stderr_blob?`, `metrics{wall_ms, fuel?, memory_peak_bytes?, stdout_bytes, stderr_bytes, setup_ms?}`.

`metrics.fuel` is the fuel the execution consumed, or **absent (`null`, unknown, never `0`)** when the engine cannot give it.
Wasmtime keeps the fuel counter in a register of the running function and writes it to the store only on a call, a return, `unreachable` and when the fuel runs out.
A run that ends anywhere else, in guest code (`deadline` and `cancelled`, which are epoch interruptions; a trap such as an out-of-bounds access; a refused memory growth), leaves the store's counter stale, so its figure is not recorded.
The figure is recorded for `exited`, `fuel_exhausted`, `unreachable` and for an end raised by a host call (`output_limit`).
`wall_ms` says how long a run that ended without a fuel figure lasted.

| `termination` | Meaning | `exit_code` |
|---|---|---|
| `exited` | The program ended by itself | present |
| `trapped` | A WASM trap (detail names it) | absent |
| `fuel_exhausted` | LIM-S1 reached | absent |
| `deadline` | LIM-S2, LIM-O4, LIM-O5 or LIM-H1 reached | absent |
| `memory_limit` | LIM-S3 or LIM-H2 reached | absent |
| `output_limit` | LIM-S4 reached (a host tool's output past LIM-H4 is cut, not ended) | absent |
| `process_limit` | LIM-H3 reached where the tree is ended for it (the macOS count watchdog); where the kernel refuses the extra process instead (Linux, Windows), the tool sees a failed `fork` and its own ending is reported | absent |
| `cancelled` | Cancelled by the user or by a task transition | absent |
| `host_fault` | The worker, sandbox or tool infrastructure failed (detail: `invalid_module`, `unavailable`, `worker_died`) | absent |

### 7.5 Failure causes and dispositions

| Cause | From | Disposition |
|---|---|---|
| `tool_error` | `exited` with non-zero code; a tool's structured failure; `trapped`; MCP `isError` | feedback |
| `timeout` | `deadline` | retry when idempotent and executions < LIM-T3, else feedback |
| `resource_exhausted{limit}` | `fuel_exhausted`, `memory_limit`, `output_limit`, `process_limit` | feedback |
| `sandbox_fault{detail}` | `host_fault` | retry once for `worker_died` when idempotent, else feedback; `unavailable` halts with `tool_unavailable` |
| `tool_unavailable` | an MCP server or host tool not reachable | retry per REQ-TOOL-009, then halt `tool_unavailable` |
| `output_invalid` | result violates the output schema | feedback |

The workspace quota is not a cause of an execution: a built-in write over it is rejected `budget{workspace}` at stage 10 (§6.3), and an execution that grows the tree past LIM-W1 succeeds and keeps its writes, after which the task halts `workspace_quota` at the step boundary (§5.2).

**An action that cannot be undone and was ended by the runtime** (an external write, a host write, an external read that is not idempotent: "After `unknown`" halt `unknown_outcome` in §7.2) has an unknown outcome when its execution started and the runtime,
not the tool, ended it: at `deadline`, `fuel_exhausted`, `memory_limit`, `output_limit`, `process_limit`, `cancelled` or `host_fault{worker_died}`, or by an MCP connection lost after the call was sent,
a failed write of the request included, since it cannot tell whether the whole request reached the server (`host_fault{worker_died}` too).
It is recorded `unknown`, not `failed`, its observation's status is `unknown` (the observation and `action.finished` keep the cause that says how the runtime ended it: `timeout`, `resource_exhausted`, `sandbox_fault`), and the task halts `unknown_outcome` with the action listed, as after a crash (§16.3, REQ-PERS-008): a `failed` record would let the model try again an effect that may have happened.
The table above applies to such an action only when the tool itself reported its end (an exit code, a structured failure, MCP `isError`, an output that violates the schema), or when nothing was started (`host_fault{invalid_module}`, `host_fault{unavailable}`, and a call that never left: the server not reachable, the request not handed to the transport (every `send:` failure of the SDK), or its restart limit LIM-X3 reached, each the cause `tool_unavailable`).
A `trapped` end is the guest's own.

A failed `workspace_write` execution is rolled back before feedback (REQ-TOOL-010).
Dispositions never consult the model.

---

## 8. Observations (REQ-CTX-006, REQ-CTX-009)

```json
{
  "observation_id": "…", "action_id": "…", "tool": "run_script",
  "status": "failed", "cause": {"cause": "resource_exhausted", "limit": "fuel"},
  "rolled_back": true,
  "payload": {"termination": "fuel_exhausted"},
  "stdout": "Processing item 4500…\n[… 48213 characters omitted …]\n…",
  "stderr": "",
  "notices": [{"code": "output_truncated", "stream": "stdout", "total_bytes": 52213}],
  "metrics": {"wall_ms": 30012, "fuel": 10000000000, "memory_peak_bytes": 1048576, "stdout_bytes": 52213, "stderr_bytes": 0}
}
```

| Field | Asserted by | Class |
|---|---|---|
| `status`, `cause`, `rolled_back`, `notices`, `metrics` | runtime | envelope, fixed vocabularies |
| `payload` | tool, validated against its output schema | external data |
| `stdout`, `stderr` | tool | external data, excerpts per LIM-C2 |

The example is the record, but for `created_at` and `full_payload`.
The model reads `status`, `cause`, `rolled_back`, `payload`, `stdout`, `stderr` and `notices` as one labelled segment (§15.2); the ids, `metrics` and `full_payload` are the record's, for the user and the store.

Every observation's payload, from any provider, is bounded last by the runtime at LIM-I19, after its redaction (`Observation::bound_payload`): a tool's own bound comes first, the runtime's acts only on a payload still over it, and `content_truncated` is said once (the tool's total, when it said one).
An observation may carry `full_payload` (an external tool's whole cleaned result, kept for the user when the copy the model reads was cut, itself bounded by LIM-S4; never in a context segment).
A result whose structure alone exceeds LIM-I19 reaches the model as `{"truncated": "…", "total_chars": N}`.
`content_truncated.total_chars` is the sum of the full lengths of the strings and keys a result's bound cut, or its serialized size when it was replaced.

Notice codes: `output_truncated{stream, total_bytes, captured_bytes?, copy_cut?}` (`captured_bytes`, the bytes kept, only on the notice the worker sends when the capture itself was cut: a script's stream past LIM-S4, a host tool's past LIM-H4; a script is stopped at the bound, so its `total_bytes` equals its `captured_bytes`, and a host tool's `total_bytes` is the stream's whole size; `copy_cut`, only on the excerpt's notice and only when true, the user's stored copy itself cut by a redaction that lengthened the text),
`content_truncated{total_chars}`, `entries_truncated{total}`, `entries_skipped{reason, count}` (reason from `symlink`, `too_large`, `unreadable`), `invalid_utf8_replaced{stream}`, `characters_removed{count}`,
`symlink_omitted{path}` (in the vocabulary, which is covered; nothing sends it, because the workspace is made before any observation exists: a link left out of a workspace is said as §14.2 and §15.1 say), `secret_redacted{name}`, `rolled_back`, `retried{attempt}`, `host_tool_not_started{reason}` (with `host_fault{unavailable}`: the command, its temporary directory or the spawn),
`content_omitted{count}` (the content blocks of an MCP result that are not passed on as its payload, wherever they stand), `stopped_before_start` (with status `cancelled` and no execution: a stop signal came after the action's step had begun and before the action began, §19.2; or the task's deadline passed while the action waited for an execution slot, and the task then halts `budget_deadline`; or after the action was recorded begun but before anything was sent, when a wait before the send (an MCP server's pin check) ends at the first stop signal).
Every code carries at most the keys named here.

Only the task's workspace and the results of the tools it was granted can enter an observation: what a built-in tool, a script or a module reads in the workspace, the result of a tool server, and the output of a host tool, which reads the workspace and the read paths its declaration names (§13.5).
`host_read` and `host_write` grants are reserved and refused, so no granted host path enters one.
The goal and the user's answers are the user's own text (REQ-PRIV-001).

What a built-in tool (`read_file`, `list_dir`, `search_files`) reads from the workspace is the user's project: its `payload` loses only the tag characters (U+E0000 to U+E007F), from every string, and says so in one `characters_removed{count}` (REQ-CTX-008, CLR-11).
Every other character reaches the model as it is in the file: the joiners and variation selectors that Persian, Indic scripts, emoji and Japanese names need, a byte-order mark, a form feed, a direction control.
The removal is made where the outcome becomes an observation (`Observation::from_outcome_with_streams`), before the redaction and the bound; the streams of scripts and host tools and the results of tool servers keep the whole rule of `sanitize`.
A path in `list_dir` or `search_files` that held a tag character reaches the model without it; a later call with that path finds no such path, and is refused as for any path that is not there.

---

## 9. Capabilities and policy

### 9.1 Grants (REQ-CAP-002)

| Kind | Scope | Effect |
|---|---|---|
| `tool{name}` | one tool | the tool is visible and usable |
| `host_read{root, patterns}` | a directory outside the workspace, within a ceiling root | `host_read` actions on matching paths; **reserved**: no tool has that effect (DR-016) |
| `host_write{root, patterns}` | a directory outside the workspace, within a ceiling root | `host_write` actions on matching paths; **reserved**: no tool has that effect (DR-016, DR-017); promotion is the user's verb and needs no grant |
| `network{domains, ports}` | destination allowlist | `external_*` actions whose destination arguments match |
| `host_tool{name}` | one declared host tool | `run_host_tool` for that tool: the grant alone makes the gateway visible; `run_host_tool` is never a `tool` grant and never listed in `tools` |

Implicit, never granted explicitly: reading and writing inside the task's own workspace.
A reserved kind is part of the vocabulary (REQ-CAP-002) but not of the interface until a tool uses it: the CLI refuses to issue it and the configuration refuses a non-empty `host_read_roots` or `host_write_roots`, each with the reason, so that no grant ever changes nothing.
A grant record carries `grant_id`, `task_id`, `kind`, `scope`, `issued_by`, `issued_at`, `status` (`active`, `revoked`, `expired`), `valid_until?`.
No request of this release sets `valid_until`, so `expired` is a covered word that no grant reaches.

### 9.2 Ceiling and profiles (REQ-CAP-003, REQ-CAP-009)

One ceiling, `[policy.ceiling]`, bounds every task whatever its profile: the host roots, the network domains, the tools and host tools a task may be granted, and `max_steps`, `cpu_share` and `effort_max`; the other budgets are bounded by the ranges of the limits register.
A request beyond it is `denied`, whoever makes it.
A profile is the set a task starts with, within that ceiling.
Shipped profiles:

| Profile | Tools | Writes | Approvals | Budgets |
|---|---|---|---|---|
| `read_only` | `read_file`, `list_dir`, `search_files` | none | — | defaults |
| `workspace` (default) | the eight built-in tools (§11) | workspace only | tools listed by the administrator | defaults |
| `project` | the eight built-in tools (§11), as `workspace` | workspace only | as `workspace` | defaults |

The user's view of the profiles is [Profiles](../reference/configuration.md#profiles).
Promotion is the user's command under every profile, asks first, and is no tool (REQ-SEC-015); the profile key `promote` is accepted and has no effect.
A profile's `tools` are the `tool` grants issued at creation and its `host_tools` the `host_tool` grants (none in any shipped profile); the user adds within the ceiling.
`approval_tools` may name `run_host_tool`: approval then covers every host tool.

A task records the policy's content hash and `config_version` at creation (REQ-CAP-010; §22.6).

### 9.3 Grant lifecycle

`active → revoked | expired` (`expired` is reached by no grant of this release).
A grant never widens (REQ-CAP-006).
The active set's hash (REQ-CAP-007) is recorded on every action and approval.

---

## 10. Approvals and questions

### 10.1 Rendered request (REQ-APR-002, REQ-APR-003)

```text
Approval required · task 018f… · step 7
Tool         delete_path
Effect       workspace_write · reversible: yes · idempotent: yes
Will         delete "build" from the workspace
Arguments    path = "build" (resolved: …/workspaces/018f…/tree/build) · recursive = true
Grants used  tool:delete_path
Model's stated reason (untrusted): "remove stale build outputs"
Expires      never
[a]pprove   [r]eject (the model proposes again)   [h]alt (reject and halt)   [g]rant …   [v]iew (every argument in full)
```

The keys of the card, and what each does, are the command line's: [The approval prompt](../reference/cli.md#the-approval-prompt).
The card says what `[r]eject` does for this task, which the profile's `on_reject` decides (REQ-APR-007): "(the model proposes again)" under `continue`, "(and halt: this profile's on_reject)" under `halt`.
`[h]alt` always halts.
The plan's card follows the same rule.

**For a task whose profile the configuration does not have,** the card shows `[r]eject` with no parenthesis: it makes no claim, because until the profile is back the runtime refuses a rejection of that task (`invalid_request`, naming the profile) and cannot run its next step.
**Every decision that would set such a task running is refused the same way,** before anything is recorded: `approve` (of an action or a plan), `answer` and `task resume`.
The task stays as it was, waiting at its card, as it does for a backend the configuration does not have.
**A step that nevertheless cannot read its task's profile halts the task** `policy`, with the `halt_detail` `profile_not_in_policy` naming the profile, and a follower is answered.
A task is never left `running` by a step that failed before it ran anything.

Every external string is quoted; control, invisible and bidirectional characters are removed with a notice; paths are absolute and canonical; the whole request is at most LIM-I6 characters.

**No argument is ever hidden.**
The request names every argument.
Destinations and paths come first.
Each value is bounded to its own share of LIM-I6, and a cut value says that it is cut and how many characters are left out; the request is never cut so that an argument disappears.
Before deciding, the user can see every argument in full, sanitized: the prompt's `[v]iew` choice and `mimlys task show <task> --arguments` print them.
An action whose arguments cannot all be named within LIM-I6 is not put to the user: it is rejected with a stated reason.

### 10.2 Approval record (REQ-APR-004 to REQ-APR-006)

`approval_id`, `task_id`, `action_id`, `action_hash`, `grant_set_hash`, `rendered`, `model_reason`, `requested_at`, `expires_at?`, `status` (`pending`, `approved`, `consumed`, `rejected`, `expired`, `invalidated`),
`decided_at?`, `decided_by?` (session and OS user), `invalidation?` (why an `invalidated` request was withdrawn: `action_changed`, `grants_changed`, `grant_revoked` or `task_cancelled`), `note?`,
`halt?`, `arguments?` (every argument in full, sanitized, in the card's order, with the resolved path of a path parameter; what `[v]iew`, `task show --arguments` and `pending_approval.arguments` show; a record that holds none is filled in from the action when the control API shows the request).

Lifecycle: `pending → approved → consumed`, or `pending → rejected | expired | invalidated`.
Invalidation happens when the action hash or the grant-set hash differs from the recorded one, when a used grant is revoked, or when the task is cancelled (`task_cancelled`).

### 10.3 Questions (REQ-APR-010)

`question_id`, `task_id`, `step_id`, `text`, `asked_at`, `expires_at?`, `status` (`pending`, `answered`, `expired`, `withdrawn`), `answer?`, `answered_by?`, `answered_at?` (when the question was answered, expired or withdrawn).
A question is `withdrawn` when the task is cancelled while it waits, recorded with `question.withdrawn` in the cancel's write.
The answer enters the next step labelled `user`.

### 10.4 A decision names what it answers (REQ-APR-007)

A card can stop being the pending request while a person reads it: a grant from another terminal, or a revoke of a tool grant for another tool than the action's, asks the request again under a new `approval_id` (§16.2), and a plan rejected elsewhere is followed by another version.
A grant is **used** by an action when it is the grant of the action's own tool; a grant of any other kind counts as used by every action, so the revoke of one withdraws the request and the action is rejected `denied`.
A decision sent for "the task" would then answer a request its person never saw.
The reason is given in RFC 019.

- **The request names what it answers.**
  `approve_action` and `reject_action` take an optional `approval_id` (an approval) or `plan_version` (a plan-first task's plan); at most one, or `invalid_request`.
  When it names what is not pending at that moment (another request, another version, or a kind the task does not wait for: a plan approved elsewhere is followed by actions that wait for approval), the request is refused with `state` and decides nothing.
  The detail is the task's (`state`, and `pending` while it waits) and, when something else waits, its `approval_id` or `plan_version`.
- **The CLI's prompt always names it.**
  The card and the plan the follower showed are the ones its decision names.
  On the refusal it reads the task again.
  When a card waits for the same action, or a new version of the plan, it says one line, that the request was asked again (or that the plan was replaced), and shows it.
  Otherwise it says one line, that the key decided nothing because the request (or the plan) is not pending, and goes on as it would: it shows the card that waits, or follows the task.
  It never says who decided, nor how: the store says, and the follower's own lines after it tell what the task does.
  A grant chosen at the card (`[g]`) is not a decision and names nothing.
- **The commands take it as a flag:** `approve <task> --approval <id>`, `reject <task> --approval <id>`, and `--plan <version>` for a plan;
  the id is the one `task show --json` gives as `pending_approval.approval_id` (a prefix of four characters or more, as a grant's).
  Without a flag, `approve <task>` and `reject <task>` keep their meaning: what is pending.
- **No peer drops the field:** a client and a daemon of different runtime versions are refused at the hello (§20), so the field travels within frame version 1 and hello version 1.
- **Questions need none:** a question, once asked, is withdrawn only by a cancel, which ends the task, and is never replaced while the task waits.

Silence, malformed input, model text and tool output never count as an approval (REQ-APR-008).

---

## 11. Built-in tools (REQ-TOOL-003)

All paths are relative to the workspace root; absolute paths and `..` segments that leave the root are `denied` at stage 7.

| Tool | Input | Output | Effect |
|---|---|---|---|
| `read_file` | `path`, `start_line?` (≥ 1), `max_chars?` (≤ LIM-I19, default LIM-C2's head plus tail; a ceiling, not a promise: the longest prefix whose serialized payload fits LIM-I19 is returned, with `truncated`, the `line_range` actually returned and `content_truncated`) | `content`, `truncated`, `total_chars`, `line_range`; `tool_error{line_out_of_range}` with `total_lines` when `start_line` is past the end; a file over LIM-W3 is refused `tool_error{too_large}` with `max_bytes` | `workspace_read` |
| `write_file` | `path`, `content` (≤ LIM-W3) | `bytes_written`, `created`, `parents_created` (missing parent directories are created) | `workspace_write` |
| `replace_in_file` | `path`, `find`, `replace`, `occurrences?` (default 1; 0 = all) | `replaced` | `workspace_write` |
| `list_dir` | `path`, `depth?` (1–3) | `entries[]{path, type (file, dir, symlink), size}`, `truncated` (LIM-I7); links are listed without their target and never descended | `workspace_read` |
| `search_files` | `pattern` (regex), `glob?`, `max_results?` (≤ LIM-I7) | `matches[]{path, line, text, truncated?}`, `truncated`; links, files over LIM-W3 and unreadable files are skipped and counted in `entries_skipped` | `workspace_read` |
| `delete_path` | `path`, `recursive?` (the root is refused, `is_root`; a directory that is not empty needs `recursive`, else `not_empty`) | `deleted` | `workspace_write` |
| `run_script` | `language` (a language of a configured interpreter; `javascript` is the one that ships, §12), `source`, `stdin?`, `args?`, `mode` (`read_only`, `read_write`; default `read_write`) | execution result (§7.4 fields) | `workspace_read` or `workspace_write` by `mode` |
| `run_wasm` | `module` (path), `args?`, `stdin?`, `mode` | execution result | by `mode` |
| `run_host_tool` | `tool` (a declared name the task holds a `host_tool` grant for), `args?` | execution result | as declared (§13.5) |

`run_host_tool` is visible through `host_tool` grants (§9.1), at tier `full` only.
Every built-in tool that opens a file looks at the path first, opens it without blocking and looks again through the handle, and refuses what is not a regular file (`tool_error{not_a_file}`, `tool_error{is_directory}`), so that a named pipe or a device at a path is refused by name and never waited for.
`replace_in_file` fails with `tool_error{no_match}` or `tool_error{ambiguous}` when `find` matches a different number of times than requested.
Every tool is idempotent except `run_*`; every built-in tool's resource profile is `builtin` except `run_*` (`sandbox`, `host`).

### 11.1 External tools (MCP)

External tools appear with the name `<server>.<tool>` and the declaration of REQ-MCP-004.
They are visible only with a `tool` grant; `rypsok.engine_status` is not granted by default.
The rest follows RFC 009:

- **Servers are children** (REQ-MCP-001; `[servers.<name>]`, §19.1): an explicit environment (`env_allow` copied from the runtime's, `env_secrets` by reference, nothing else), started at the first need within LIM-O6 through the pinned SDK (`rmcp`, pinned to an exact version in `Cargo.toml`) in their own process group or Job Object, ended at runtime exit by closing stdin and then killing the group after LIM-O16 (per server `shutdown_ms`, longer than the server's own graceful shutdown: rypsok's is 3 s by default);
  a dead server is restarted at the next need, at most LIM-X3 times per task in one runtime process (a new process, such as a `task resume` from the CLI, starts with the whole allowance, as the worker's does): a task's first need of the server is free, and every start made for that task after it counts, the one made by the pin check before a call included;
  a start made for no task (a listing, `status`, the import) never counts for any task, a refusal once given stays for the task's life, and the counts are cleared when the task ends;
  whatever ended the process (its death, or the kill after LIM-O2: a server that does not honour a cancellation is a fault too).
  A listing made for no task (`status`, the import at startup) is never counted: whether a start counts for a task depends only on whether it is that task's first need of the server, and what a listing or another task did before changes nothing.
  A server that cannot be reached or started at the pin check is `tool_unavailable`, not a changed definition: the tool stays pinned.
  Past the limit its tools fail `host_fault{unavailable}` with the cause `tool_unavailable` and the reason `restart_limit_reached`: no call was made, so no outcome is unknown (§7.5).
  Standard error is logged through the redactor; `server.started{server, version}` and `server.stopped{server, reason}` are recorded.
- **Import at task creation.**
  Each listed tool becomes `<server>.<tool>`: description sanitized and cut to LIM-I2 (`description_truncated` in the import record), the input schema converted to the flat parameter model (string, integer, boolean, enum, string array, one nested object; at most LIM-I3 parameters, depth LIM-I4; a parameter may not use `anyOf`, `oneOf`, `allOf`, `$ref`, `not` or `patternProperties`), the output schema kept whole for validation (it may use `anyOf`, `oneOf` and a local `$ref`, `#/$defs/…` or `#/definitions/…`), annotations recorded and never used, the server's instructions recorded and never placed in the context.
  A tool outside the model is **unavailable with a named reason** (`schema_unsupported`, `too_many_parameters`, `destination_unknown`, `destination_not_string`, `output_schema_unsupported`, `definition_invalid`, `definition_too_large` past LIM-I20, `too_many_enum_values` past LIM-I21), shown by `status`, never shown to the model.
  A parameter's name and a nested key are ASCII letters, digits, `_`, `.` or `-`, at most LIM-I10;
  an enumeration value is sanitized and cut to LIM-I5;
  an output schema is held to LIM-I13, LIM-I14 and LIM-I15, and validating one result to LIM-I16 visits (`output_invalid`: "the schema was too costly to check").
  A listing reads at most LIM-I11 pages and LIM-I12 tools, the whole listing within LIM-O6.
  Every listing asks the server: the SDK's response cache is off, so a failed listing is `unavailable`, never an earlier list (THR-25).
  Its reasons, which `status` and `tool_unavailable`'s payload show, are `list:<kind>` (the kind of an SDK error: `protocol`, `transport`, `closed`, `response_shape`, `cancelled`, `timeout` or `other`), `list:too_many_pages`, `list:too_many_tools`, `startup_timeout`, `startup_cancelled`, `shutting_down`, and `restart_limit_reached`, which keeps the reason of the last start when that one failed (`restart_limit_reached (last: list:protocol)`).
  Every definition is hashed (LIM-U6) and pinned with `tool.pinned`; the records sit on the task's versions (`tool_imports`).
- **Every request to a server is bounded:** a listing, each of its pages and a call each have a deadline (LIM-O6 for a listing, LIM-O5 for a call) and observe the task's interruption;
  a listing has a bound on its pages and tools;
  no lock is held across a wait that is not bounded, so a server that stops answering never holds a step, another call or the runtime's exit.
- **A destination is a string:** a destination parameter whose schema is not a string makes the tool unavailable at import, with the reason;
  at stage 7 a destination argument present with another type is `destination_not_granted`.
- **A destination is judged as it is sent:** a destination argument is admitted only when its parse serializes back to the same text (an empty path's `/` aside) and holds no user information;
  otherwise it is `denied` with `destination_not_canonical`, whose hint gives the canonical form, so the grant check and the server read one address.
  A destination is judged again before every call, including the call the model proposes after a `redirected` result: the runtime never follows or reads a redirect itself.
  The string is never rewritten: the user approved what the model wrote.
- **What a server writes on standard error is bounded:** a line is cut at a length bound and marked, and the lines past a rate bound are counted in one line;
  the bounds are LIM-I17, LIM-I18 and LIM-O18.
- **Effects from the administrator** (`[servers.<name>.tools.<tool>]`: `effect`, `idempotent`, `destination_arguments`, `timeout_ms`).
  Undeclared: `external_write`, not idempotent, no destinations, LIM-O5.
  `reversible` is always false.
  A declaration admits the tool to the ceiling; `policy.ceiling.tools` may name an undeclared tool, which then runs under the restrictive defaults (`check` warns).
  Shipped profiles list no external tool.
- **Pinning holds.**
  A definition changes only after a restart or `notifications/tools/list_changed`;
  at the next step boundary the changed tool is unpinned once (`tool.unpinned`), omitted from the definitions, and named to the model in a `feedback kind="tool_unavailable"` segment;
  the hash is compared again at call time (`tool_error{definition_changed}` on the race).
  A new task pins the new definition.
  **The pins hold in every process the task runs in:** what the model is shown and what a call is checked against is the task's pins, not what a server lists when the task is next opened;
  a task resumed in another process, or after the daemon restarted, has a definition the server lists otherwise unpinned at its first boundary, whether or not the server is running then, and is never shown a tool it did not pin.
  A call is checked against the task's pin: a tool the task did not pin is never sent, whatever the server lists (`tool_error{definition_changed}`).
  A boundary compares the pins whoever relisted last (the call's own check, a `status`, another task), and `tool.unpinned` is written once per tool and task, across processes.
- **An unanswering server costs one wait in a step.**
  A server whose listing fails, at the step's boundary or at a call's own pin check, is not asked again until the next boundary: each later call to it in that step, a retry included, is `tool_unavailable` with that listing's reason at once.
  This holds whatever the order in which the server's `list_changed` arrives against the boundary, which the transport does not fix.
- **What reaches the model is bounded as a whole.**
  A result is bounded in total, after its output schema is checked, by cutting its longest strings first so that it stays valid JSON;
  its cuts are said in one `content_truncated` and its removals in one `characters_removed`, with totals;
  the full bounded result is kept for the user.
  One imported tool's rendering and the number of values of one enumeration are bounded at import: past either the tool is unavailable with the reason.
  A grant that would make the visible definitions exceed LIM-I1 is refused, naming the tool, so that the definitions never fail a step.
  The bounds are LIM-I19 (a result), LIM-I20 (one tool's rendering) and LIM-I21 (an enumeration's values); the definitions visible at a step boundary over LIM-I1 anyway halt the task once, `definitions_too_large`.
- **Calls.**
  One `tools/call` per execution under the deadline of REQ-TOOL-006 (never below the server's `max_call_ms`);
  `structuredContent` (else the text content parsed as JSON, else the text) validated against the pinned output schema (`output_invalid` otherwise);
  `isError` → `tool_error{<kind>: <message>}` with the error object as the payload, so the model reads rypsok's `invalid_request`, `denied`, `unavailable`, `redirected`, `unsupported_content` and `too_large` as they are meant;
  every string and key sanitized and redacted, then the output schema checked, then the result bounded in total (the bullet below);
  the server's standard output is read through a bound of LIM-I22 bytes per message: past it the stream ends with an error, the call ends as for a server that ended, the process and its group are killed at once, `server.stopped` keeps its reason `died`, and the log says why at `warn`;
  redirects never followed: the model re-proposes and stage 7 validates the new destination.
  Cancellation sends `notifications/cancelled`; a server that has not stopped within LIM-O2 is killed.

mimlys exposes no MCP server (REQ-MCP-010).

---

## 12. Sandbox profile (REQ-SBX-001 to REQ-SBX-012)

| Item | Value |
|---|---|
| Engine | Wasmtime, pinned on its long-term-support line (REQ-ARCH-007); wasip1 core modules |
| Guards | fuel LIM-S1; epoch deadline LIM-S2 with tick LIM-S7 (armed past the ticks the ticker owes, which it delivers at once after a stretched sleep, plus one: an execution never ends before its deadline and at most two ticks after it); memory LIM-S3; each independent |
| Filesystem | preopened `/workspace` (read-write or read-only by `mode`); preopened ephemeral `/tmp` discarded after the execution; nothing else |
| Network | none; no socket capability |
| Environment | empty; `args` and `stdin` as declared |
| Output | stdout and stderr captured, LIM-S4 each; `output_limit` on overflow |
| Clocks | granularity LIM-S6; fixed clock and random seed in replay mode |
| Host functions | WASI only |
| Interpreters | pinned builds verified by SHA-256 and stored under `<data_dir>/interpreters/<sha256>.wasm`; the binary carries each shipped build's URL and SHA-256, and `mimlys interpreters install` downloads the artifact; JavaScript (QuickJS-NG, wasip1) ships, and another language is added by a configured module with its SHA-256 (`[interpreters.<language>]`, §19.1); compiled once per worker process and shared read-only by its executions |
| Modules | ≤ LIM-S5; validated before instantiation |
| Overhead | setup time measured per execution; target LIM-S8 |

`mimlys interpreters install <language>` downloads the shipped build's artifact within LIM-O9 and verifies its SHA-256 before anything is stored.
A transient failure (no connection, a timeout, HTTP 429 or 5xx) is retried LIM-O10 times with the waits LIM-O10 states; any other status is not retried.
When the download still fails, the error is `unavailable` with `component: "download"` (§18), naming the URL, the last status and the remedy `--from FILE` (an artifact obtained another way, verified by the same hash);
never `internal`, which says the runtime is at fault.

---

## 13. Worker and confinement

### 13.1 Worker (REQ-ARCH-008)

One worker at a time serves a runtime's executions, spawned through the confinement interface at the first execution (on macOS and Windows a worker per task: the first execution of another task replaces it, §13.3; beside it run the dependency step's one-shot worker, §13.5, and the confinement probe's worker, §13.4) (its start, including the compilation of the interpreters, is bounded by LIM-X4), talking over its standard input and output in frames of a 4-byte big-endian length followed by one JSON object whose first field is `version`: the requests `probe`,
`execute` (with an optional `replay{seed, clock_ms}`), `cancel`, `shutdown`, and the responses `probe_result{clauses, engine_version, interpreters, interpreter_errors, cgroup?}`, `execution_record`, `error` (message types in `mimlys-exec::protocol`).
The protocol is version 2: an `execution_record`'s streams travel as standard padded base64 text, at about a byte a byte.
A frame is at most `2 × base64(max(LIM-S4 as configured, LIM-H4)) + 64 KiB`, LIM-S4 held within its range, and both sides derive the limit from the same bounds;
a frame is read as it arrives, never allocated by its declared length.
A peer of another version is refused by name at the handshake, before any work (the runtime: `the worker speaks protocol version n, this runtime 2`; the worker: the same, then it exits 2), and a frame above the limit ends the execution as `worker_died`, never a hang.
One execution is in flight at a time (LIM-X2); `cancel` names it and must end it within LIM-O2.
The worker's death ends in-flight executions with `host_fault{worker_died}` and is counted against LIM-X3; beyond LIM-X3 the task's executions are `host_fault{unavailable}`.
The `mimlys-worker` binary is built by the `mimlys` crate from `mimlys-exec::worker_main`, so one install ships both.

The runtime's worst-case memory is LIM-X2 × LIM-S3 plus a base per worker: 177 MiB in a release build (measured on the development of 0.7, 2026-10), the compiled interpreter included (REQ-SCHED-003).

### 13.2 Confinement contract (REQ-CONF-001)

| Clause | Guarantee | Mandatory |
|---|---|---|
| F | Explicit read set (data directory subtree, temp, declared toolchain and system paths) and explicit write set (the worker: the workspaces and temp, and on Unix `/dev/null`; a host tool: its own task's workspace only, its tree and its temporary directory); nothing else visible or writable, and no Unix socket reachable outside the write set (§13.3) | yes |
| N | No network, loopback included | yes |
| E | Explicit environment; nothing inherited | yes |
| K | Whole process tree terminated when an execution ends, by itself or on cancel, deadline or runtime exit | yes |
| P | No privilege gain | yes |
| M | Memory ceiling for the tree (LIM-H2) | best-effort allowed; status says so |
| C | Process count (LIM-H3) and wall clock (LIM-H1) | wall clock mandatory (runtime timer); count best-effort allowed |

### 13.3 Backends (REQ-CONF-005)

The worker confines itself at start from a specification the runtime passes (the read set: the interpreters, the worker binary as a file (RFC 017), the declared toolchain paths, the system's directories; the write set: the workspaces and the temporary directory, and on Unix `/dev/null`; whether network is denied; LIM-H2 and LIM-H3), before reading its first frame and before any thread exists, and reports per clause what held with the primitive's name.
Each rung is tried from the strongest down:

| Platform | F | N | E | K | P | M | C |
|---|---|---|---|---|---|---|---|
| Linux | Landlock, at the kernel's ABI, abstract Unix sockets scoped where the ABI allows (`landlock_resolve_unix`, or `landlock+seccomp_no_unix_socket` below ABI 9); the read set holds no `/proc` entry that shows another process (REQ-CONF-011) | seccomp denying `socket` outside `AF_UNIX` and, always, `io_uring_setup`, `io_uring_enter` and `io_uring_register` (`seccomp`); with Landlock ABI 4 or later also TCP `bind` and `connect` handled with an empty allow-set (`seccomp+landlock_net`); the dependency step's worker keeps the `io_uring` denial and omits the rest (REQ-CONF-012) | explicit environment | `cgroup.kill` of the `tool` sub-cgroup of the worker's own cgroup, which every process a host tool starts joins before it runs (`cgroup_kill`); else the worker as child subreaper with a `/proc` walk that kills every descendant within LIM-O2 (`subreaper`): re-parenting cannot escape a subreaper | `no_new_privs` and the seccomp filter denying `ptrace`, `process_vm_readv`, `process_vm_writev`, `mount`, `keyctl`, `bpf`, `unshare`, `setns`, module and kexec loads (`no_new_privs+seccomp`); the runtime and the worker are non-dumpable (`PR_SET_DUMPABLE` 0), so a same-user process cannot read their memory or environment (REQ-CONF-012) | `memory.max` of the worker's cgroup where the session delegates the controller (`cgroup_memory_max`), else `RLIMIT_AS` set in each host tool's process between fork and exec, never in the worker (`rlimit_as`, best-effort) | `pids.max` of the worker's cgroup where delegated (`cgroup_pids_max`), else the runtime's wall clock alone (`wall_clock`, best-effort) |
| Windows | an AppContainer per installation (`mimlys-<hash of the data directory's identity>`: its volume's serial number and file id, so every spelling of the directory names one container), the container SID granted read on the toolchain paths, the interpreters and, as files with an entry that nothing inherits, the worker binary and each configured interpreter module (RFC 017: their directories are never written), and read on `<data>/tmp` and on the system's own directories that the runtime reads from its environment (`SystemRoot`, `ProgramFiles`, `ProgramFiles(x86)`: `fixed_read_paths`), and nothing on the workspaces: each task's `tree` and `tmp` carry that task's capability with read, write, execute and delete, never `WRITE_DAC`, `WRITE_OWNER` or `GENERIC_ALL`, so a tool can change no file's permissions, by access-control entries that `toolchain grant` and `revoke` add and remove (`appcontainer`) | no network capability on the container (`appcontainer`); the dependency step's worker carries the internet client capability (loopback stays closed to containers) | explicit block; `TEMP`, `TMP`, `USERPROFILE`, `LOCALAPPDATA`, `APPDATA` inside the workspace's temporary directory, `SystemRoot` forwarded | a Job Object with kill-on-close and breakaway forbidden, joined before the first instruction runs (`job_object`); every host tool in a job of its own nested in the worker's | a restricted, low-integrity primary token together with the container where the system accepts one (`restricted_token+appcontainer`), else the container's own lowbox token (`appcontainer`) | `JobMemoryLimit` of the worker's job (`job_object`) | `ActiveProcessLimit` of the worker's job (`job_object`) |
| macOS | one Seatbelt profile for the worker and its tools, self-applied, `(deny default)`, canonical read and write sets, the active developer directory read-only; other processes' information and `kern.procargs*` refused (`seatbelt`) | `(deny network*)`, DNS refused, Unix sockets only under the write set (`seatbelt`); the dependency step's own worker adds exactly outbound TCP to port 443, the name-lookup socket and the system's certificate file | explicit environment | every member of the worker's sandbox but the worker, found by listing the pids and keeping those the profile lets it inspect, killed until none remains within LIM-O2: the tool's tree, re-parented orphans included (`seatbelt_membership`); and, whenever the worker ends, the runtime's own sweep of the same members from outside the sandbox (the sweep rule below) | the kernel refuses a setuid `execve` from a sandboxed process (`seatbelt`) | the members' memory above LIM-H2, each member's the larger of its resident size and its physical footprint, polled every LIM-H6 (`rss_watchdog`, best-effort) | the members' count above LIM-H3 (`process_count_watchdog`, best-effort) |

The Linux read set (REQ-CONF-011) is: the data directory's `interpreters` and `tmp`, the worker binary and each configured interpreter module as files (RFC 017: never their directories, so nothing beside the install is readable by accident), the declared toolchain paths, `/usr`, `/lib`, `/lib64`, `/bin`, `/sbin`, the random and zero devices, and nothing of `/etc`, `/opt` or `/proc`: it was measured, under the confinement, that `cargo test --offline` needs none.
The worker alone keeps `/proc` for its descendant walk (clause K, `subreaper` rung); a host tool's process is restricted, between fork and exec, to the same sets without it (a second Landlock layer; layers intersect).
Landlock's own ptrace scoping already refuses a confined process another process's `environ`, `maps`, `fd` and `mem`;
what the narrowing removes is the `cmdline`, `status`, `stat` and network tables of the user's other processes.
Of `/etc`, only the dependency step's own worker reads anything, and only the files of this list that exist on the machine: the resolver's configuration (`/etc/resolv.conf`) and the certificate bundle `/etc/ssl/certs/ca-certificates.crt`, each because a measured failure asked for it;
and, **unmeasured**, from their families' documented layouts, `/etc/pki/tls/certs/ca-bundle.crt` (Fedora, RHEL) and `/etc/ssl/ca-bundle.pem` (openSUSE).
`status` lists them as `dependency_step_read_set_extra`.
No other worker has them, and a tool that needs another file of `/etc`, or lives under `/opt`, declares it in `read_paths`.
A `command` under an undeclared `/opt` path is refused at load with the directory to declare.
A secret that reached a process's environment is protected by the process being non-dumpable (the runtime, the worker) and by Landlock's scoping, not by its removal from the environment: `/proc/<pid>/environ` shows the environment the process started with.
An MCP server child is `exec`'d and so dumpable again; what protects its environment is the host tools' read set.

**Further rules of the confinement:**
- **No Unix socket outside the write set.**
  A pathname Unix socket is a way out of every clause: a service of the user's session reachable through one can start a program outside the confinement.
  On Linux the worker's two Landlock layers handle `ResolveUnix` (ABI 9 and later) with no rule beyond the write set;
  below ABI 9, seccomp denies `socket(AF_UNIX)` (`socketpair` stays allowed), so a tool there creates no Unix socket at all, even in its own workspace (measured: `cargo test --offline` and the dependency step need none).
  The primitive names which: F `landlock_resolve_unix` or `landlock+seccomp_no_unix_socket`; N `seccomp[+landlock_net]+` the same.
  With neither, F and N are `unavailable` (`no_unix_socket_guard`), never `best_effort`, so `accept_best_effort` cannot accept the hole.
  Abstract sockets stay scoped. macOS already admits Unix sockets only under the write set; Windows containers reach no Unix socket the container is not granted.
  F and N report `enforced` only when this holds.
- **A host tool writes only its own task's workspace and temporary directory.**
  On Linux the host tool's own Landlock layer, applied between fork and exec, holds of the data directory only its task's workspace (tree and temporary directory).
  On macOS it is made by **a worker per task**: a sandboxed process can apply no second profile, to itself or to a child (measured), so the worker is spawned for one task and the first execution of another task replaces it.
  Of the data directory, a tool writes only its task's tree and its execution's temporary directory; `<data>/tmp` is readable, not writable, on both platforms.
  On macOS a socket path in a tool's tree can exceed `sun_path`'s 104 bytes, so a tool binds a socket by a relative name.
  On Windows it is made by a worker per task as well, whose container token carries **its task's capability**: a capability SID derived from the task's identifier, and no other capability but the dependency step's network one.
  The task's `tree` and `tmp` (never the task's directory itself, which holds its workspace record) each carry one inheritable entry for that SID with the write mask, written on the empty directory before anything is copied into it, so the system's propagation has nothing to walk.
  The container's own SID has no entry on `<data>/workspaces` or on any task's directory, and only the read mask on `<data>/tmp`.
  A tool of one task therefore opens no other task's tree or temporary directory, to read or to write.
  A start whose permission record does not say `task_entries_migrated` migrates once: the container's entry on `<data>/workspaces` is removed, each existing task's `tree` and `tmp` receive their entries, and the step is recorded in `toolchain-acls.json`.
  A start interrupted during it repeats it, and `toolchain revoke --all` removes the per-task entries with the rest.
  Measured on Windows: no entry is needed on `<data>/workspaces` or the task's directory to reach the tree (traversal is not checked), a tool can list neither of them, so it learns no other task's identifier, and an entry written before the copy costs nothing;
  the migration costs about 40 µs per file.
- **A host tool's argument names no path outside its workspace:** every argument, and each part after `=` or a short option's letter, is refused when it holds a `..` component or begins with `/`, `\`, `~`, a drive (`X:`) or `\\`, on every platform, whatever `arg_pattern` admits;
  a declaration that needs such arguments says so with `allow_paths = true`, shown by `status`.
- **The runtime's wait for a host tool covers the worker's:** the runtime waits the tool's deadline plus twice LIM-O2 from its request (the worker starts its own clock after resolving and spawning, and may take LIM-O2 to end the tree);
  a worker the runtime must end after the tool's deadline has passed is recorded `deadline`, not `worker_died`, with the note in the log.
- **A task's paths are opened, not compared:** the tree and temporary directory given to a tool's layer (Linux), worker (macOS) or entries (Windows) are opened level by level without following links, and a component other than a plain name is refused.
- **The tree ends when the worker is killed, on macOS too.**
  The worker's sweeper is a member of its sandbox, so a tool can signal it and then the worker, and outlive both.
  The runtime, outside the sandbox, therefore sweeps the worker's members itself whenever a worker ends (exit, crash, kill, deadline, replacement for another task), and the next start does it for a worker a crashed runtime left (from `worker.json`, before the record is removed).
  **Each worker's profile names a marker of its own:** a mach service name, `com.mimlys.marker.<32 hex>` from 16 random bytes, admitted by one `(allow mach-lookup (global-name …))` rule.
  It is not a path, because `sandbox_check` answers "denied" for a path that does not exist, whatever the profile says.
  **A process is a member only on three answers of the private `sandbox_check`, asked in this order and no further:** it is in a sandbox;
  its profile allows the marker;
  and its profile refuses the canary, the marker followed by `.canary`.
  The canary is there because about 25 of a runner's system processes allow any name (measured), and an unsandboxed process allows everything.
  A call that fails counts as no. The loop is `sweep_with`'s, within LIM-O2, over every pid of the user but the runtime.
  A pid whose information cannot be read (a zombie) is skipped.
  **Each signal is guarded:** the start time read with the first look, and the three answers, are read again immediately before `SIGKILL`, and a pid whose start time changed is skipped. macOS has no process handle, so a gap remains between that read and the signal: measured at most 126 µs natively and 532 µs under Rosetta, against at least 25.6 s before a pid is reused (pids are allocated in sequence).
  The threat register states it.
  **Each serving worker's start verifies the test** after its probe answered, with the worker as the known member and the runtime as the known outsider.
  `status` holds its probe worker (`--hold`, released by closing its input) to verify on it.
  The next start's sweep has no member alive and verifies the outsider's half.
  If the verification fails, the outside sweep is not armed and kills nothing;
  `status` says in one line that the sweep outside the sandbox is unavailable, with the reason (`outside_sweep_unavailable` in `--json`, present only then);
  the in-sandbox sweeper alone runs;
  the tier and K are unchanged.
  A member the sweep cannot end within LIM-O2 is `tree_kill_incomplete`, at `warn`.
  The in-sandbox sweeper stays as the first layer, for a runtime that dies before its worker.
  A CI test on the macOS jobs fails if `sandbox_check` stops telling a member from an outsider.
- **The tree ends with the execution.**
  When a host tool's process exits by itself, its tree is terminated as on a cancel (`cgroup.kill` of `tool`, or the descendant walk);
  a process that survives within LIM-O2 is reported (`tree_kill_incomplete`, logged at `warn`) on every platform, and the tool layer has no right on the worker's cgroup.

The macOS read set (REQ-CONF-011) is: `/usr`, `/bin` and `/sbin`; the files `/private/etc/ssl/openssl.cnf` and `/System/Library/CoreServices/SystemVersion.plist`; the devices `/dev/urandom`, `/dev/random` and `/dev/zero`; the active developer directory, which the runtime reads from the `/private/var/db/xcode_select_link` link without running a command (else `/Library/Developer/CommandLineTools`), with an Xcode's `Contents/SharedFrameworks`; where Rosetta is installed, `/Library/Apple/usr/libexec/oah`; the declared toolchain paths; and the `xcrun` cache.
Beyond the sets, the profile lets a process read the metadata of any file and the root directory itself (the loader reads it), and execute what the read and write sets hold.
It admits one mach service, `com.apple.bsd.dirhelper`, and the worker's own marker name (`com.mimlys.marker.` and 32 hexadecimal characters), which only its profile allows.
`process-info*` and `signal` are denied for other processes, the denial made `(with no-report)` because the membership loop and the watchdogs inspect every pid at every poll, and allowed for the sandbox's members; the pid listing has no restricted form; `kern.procargs*` and `kern.proc.` are denied.
The `mDNSResponder` socket is denied explicitly, after the allows, so that no write path can reopen it; the dependency step's worker adds outbound TCP to port 443, a connect to that socket and the system's certificate file (`/private/etc/ssl/cert.pem`), and omits the explicit denial.
A command is judged against these paths and its own tool's `read_paths`, never against another tool's (§13.5).
The worker applies the profile, then checks it: every clause is `unavailable` with `seatbelt_missing` (no Seatbelt to apply), `seatbelt_profile` (the profile could not be written, for a path it cannot quote) or `seatbelt_rejected` (the profile was refused); F, N and P with `seatbelt_ineffective` when a directory that must be unreadable, or the network, was not held back; K, M and C with `membership_unverified` when the sandbox's members cannot be told from an outsider.
M and C are the watchdogs of the table, best-effort, with no resource limit of the kernel (`RLIMIT_NPROC` counts every process of the user and is not used).

The `xcrun` cache is the one file of that set that the runtime makes.
`xcrun` resolves the developer tools through a cache file in the per-user temporary directory, which the profile admits read-only;
where the active developer directory is an Xcode and the cache is absent (a Mac where `xcrun` never ran), the tools fail without it (measured).
The cache holds one entry per tool asked for, keyed with the asker's environment (measured).
The runtime therefore makes it before the worker starts, and `check` does the same before it reports: outside the sandbox, with an empty environment (`PATH=/usr/bin:/bin`), it runs `/usr/bin/xcrun --find <tool>` for each tool of a fixed list (`clang`, which the `cc` shim asks for, and the tools a Rust or C build runs through `/usr/bin` shims), natively (through `/usr/bin/arch -arm64` when the runtime itself is translated by Rosetta), each call waiting at most LIM-O8;
a call that fails or is killed leaves no partial file, which a sandboxed `xcrun` could neither use nor repair.
A host tool is never given a write rule for the cache, because the user's own unconfined `xcrun` trusts it later and a tool that could write it could choose what that `xcrun` runs.
If the cache still cannot be made, `check` and `status` say so in one line with the exact command to run (`env -i PATH=/usr/bin:/bin /usr/bin/xcrun --find clang`); the run goes on.

On Windows the parent must act, because the container, the token and the job are attributes of process creation: the runtime starts the worker suspended inside them and the worker reports what it finds in its own token and job, never what the parent intended.
The cgroup rung is tried control by control: the worker creates `<own cgroup>/mimlys-<pid>` with two leaves, `worker` and `tool`, and moves itself into `worker` (a worker that cannot make the leaf stays in the parent and says `cgroup_worker_leaf_not_made`), then sets each limit on its own, so a session that refuses `memory.max` still gives K its `cgroup.kill`;
the directories are removed when the worker ends, swept at the next start when a crash left them, and a probe's own cgroup goes with the probe.
Host tools run as children of the confined worker in the task's workspace tree, with `HOME` and `TMPDIR` in the workspace's temporary directory, `PATH` built from the declared read paths that are themselves a `bin` directory (`~/.cargo/bin`) or hold one, then `/usr/bin:/bin`, unless the declaration's `env` sets `PATH`, and the declaration's environment;
their standard streams are captured to LIM-H4 each;
their standard input is closed on every platform (the null device on Unix, on Windows a pipe whose writing end is closed before the tool starts), so a tool that reads it finds the end at once, and a tool that waits for input from the model cannot be a host tool;
the deadline and a cancellation terminate the tree.
On Windows `cargo test` cannot be a host tool: `cargo` opens the `NUL` device for the standard input of every `rustc` it starts, and a container cannot open it (measured; [the host-tools reference](../reference/host-tools.md#cargo-and-the-nul-device)).

### 13.4 Probe and tier (REQ-CONF-003)

The worker started with `--trace` (which the runtime passes when its log admits `debug` for the worker) writes one line per phase of an execution to its standard error (received, set up, returned, record sent: identifiers and durations, never content), forwarded at `debug`.
The probe is a real worker started with the specification and `--probe`: it reports every clause as `enforced (primitive)`, `best_effort (primitive)` or `unavailable: reason`; `get_runtime_status` shows the table.
The tier is `full` when every mandatory clause is `enforced`, else `core`;
a mandatory clause that is `best_effort` gives `full` only when `policy.accept_best_effort` names it, and the tier then reads `full (K best-effort, accepted by policy.accept_best_effort)` in `status` and in every host-tool approval.
An `unavailable` clause can never be accepted.
Host tools exist only at `full`.
Every host-tool approval carries a `Tier` line with the same text, so the user approving the run sees the confinement it runs under.

### 13.5 Host tools (REQ-CONF-006 … 008)

`[host_tools.<name>]` declares `command` (absolute, or a name resolved against the read paths that are a `bin` directory or hold one; never the inherited `PATH`; a command whose canonical target, after its links, leaves the read paths is refused at load naming the resolved path to declare, on every platform, so it never fails later with a bare permission error: Homebrew's `rustup` links into `/opt/homebrew/Cellar/…`),
`args` (fixed), `allowed_args` (literals the model may add), `arg_pattern` (a regular expression any further argument must match), `max_args`, `effect` (`workspace_write`: the tool writes only inside its task's workspace and temporary directory, reversible through the snapshots; `external_read` exactly when `network = true`, and only then: any other pairing is a startup error naming the valid value, so that the file says what the runtime does; `host_write` is not a host tool's effect: the worker's write set holds nothing but the workspaces and the temporary directory, and a declaration must never promise what the confinement refuses; `host_read` and `host_write` grants, and a non-empty `host_read_roots` or `host_write_roots` in the ceiling, are reserved and refused), `timeout_ms` (LIM-H1), `read_paths`, `env`, `env_allow`, `allow_paths` (§13.3) and `network`.
A declaration admits the name to `policy.ceiling.host_tools`;
`run_host_tool{tool, args}` is visible through a `host_tool{name}` grant alone (a profile's `host_tools` issues them at creation; the gateway is never granted by name, §9.1), validated at stage 7 against the grant and the declaration (`denied{argument_not_allowed}` with the `argument` position and `value`, or `max`), its effect derived at stage 9 from the declaration.
Host tools run offline;
a declaration with `network = true` is the dependency step (REQ-CONF-007): effect `external_read`, approval per profile, run by a one-shot worker whose confinement keeps every clause but N. The worker's record under the data directory (`worker.json`: the pid, on Linux its start time, on macOS its marker, each optional) lets the next runtime terminate what a crash left (`runtime.orphans_killed{count}`).
`mimlys toolchain list` shows the read set in force.
A declared `read_paths` entry that is a filesystem root, the home directory or an ancestor of it, or that directly holds a name of LIM-H5 (`~/.cargo` holds `credentials.toml`), or that is the data directory,
lies inside it or contains it (each path compared by its longest existing ancestor resolved, case-insensitively on Windows and macOS, and the data directory named as configured; the message names the data directory),
is refused by `check`, at load and by `toolchain grant` with the entry named and the narrower path suggested (`~/.cargo/bin`) (REQ-CONF-011).
On Windows a declared `read_paths` entry that lacks the container's access-control entry makes its tool unavailable with `acl_not_applied: <path>`: `status` and `toolchain list` say so and name `mimlys toolchain grant <path>`, a `host_tool` grant for it is refused with the reason, and the model never sees it;
`grant` and `revoke` are confirmed, recorded under `<data>/toolchain-acls.json` (written by a replace, never in place; a record found corrupt or unreadable stops the start and the read commands that show it, `status` and `toolchain list`, naming the file and the remedy, and is never rewritten; a permission counts as applied only when the directory's own entry, not an inherited one, holds the wanted rights and no `WRITE_DAC` or `WRITE_OWNER`) so that `revoke` leaves the path as it was,
and mimlys's own paths (applied at startup: `<data>/tmp` and `<data>/interpreters`, never the workspaces, and the worker binary and the interpreter modules as files) are refused by `toolchain revoke <path>` with the reason;
only `toolchain revoke --all` removes them.
A `toolchain revoke <path>` of a path whose directory holds no entry of the container writes nothing and says so (`applied: false`, `reason: "no_entry"`; the record's entry for the path, if any, is dropped).
The writers of one directory's permissions, across the runtimes of a machine, hold a named mutex for the whole write;
a writer that finds the mutex held says so once in the log, waits up to LIM-O7 and then refuses the write with `acl_not_applied` and the reason (`the permissions of <dir> are being written by another runtime`; at startup the start fails with it), never writing on a base read while another write was landing (the decision, `confine/dacl_wait.rs`, is proved with Verus never to write without the lock and to refuse when the wait runs out: RFC 016, REQ-TEST-018; the call order is the tests');
a lock the system will not create or wait on is refused the same way, with its own reason (`the permissions lock of <dir> cannot be taken: <system error>`), never a write without it.
Either refusal is the error kind `unavailable` (§18).
A task's own entries (on its `tree` and `tmp`, for its capability) are written with its workspace and never recorded: `toolchain list` counts them (`container.per_task_entries`), `revoke --all` finds them on disk and removes them (`per_task_entries: {removed, failed}` in its JSON when there were some), and the record's `task_entries_migrated` says that the one-time migration (§13.3) has finished;
until it has, `status` says so in one line (`permissions_migration_pending` in `--json`, present only when true) and `toolchain list --json` carries `container.migration_pending`.
After a complete `revoke --all` the record is gone, and the next start migrates again.
Orphan reaping is Linux and macOS work: on Windows the job's kill-on-close ends the tree when the runtime's handle closes, a crash included.

---

## 14. Workspace

### 14.1 Layout (REQ-WS-001)

What the data directory holds, file by file, is the table [What lives where](../reference/storage.md#what-lives-where) of the storage page, with the default data directory of each platform.
The design relies on these facts of it:

- The data directory is owner-only (mode 0700; an owner-only DACL on Windows), and so are the directories mimlys makes directly in it; a task's own directories keep the process's umask on Unix and are reachable only through those (on Windows the DACL is inherited).
- `snapshots/objects/<hash>` holds content-addressed objects, read-only, one for each content and shared across snapshots and tasks; `snapshots/manifests/<id>.json` holds the manifests.
- `snapshots/pending/<id>` is the journal of a snapshot being written (§14.3); `snapshots/deleting/<task_id>.json` is the journal of a task's deletion (§14.6).
- `workspaces/<task_id>/tree` is the task's working tree and `workspaces/<task_id>/tmp` its ephemeral per-execution temporary directory; `tmp/` of the data directory is the temporary directory of the worker and the host tools, which is the write set with `workspaces/` (and, on Unix, `/dev/null`).
- `worker.json` is the record of the live worker, which the next start reads to end what a crash left (§13.5); `toolchain-acls.json` is the container's permission record (§13.5; Windows).
- `run/`, the registry of the runtimes and a daemon's socket, is inside the data directory only when the default data directory is used: [The registry](../reference/storage.md#the-registry).

`mimlys.holder` (pid and RFC 3339 time of the process holding `mimlys.lock`, written by the writer after it takes the lock and removed before it releases it) lets a reader name the holder without reading a lock file that Windows keeps closed to others (REQ-PERS-013).

### 14.2 Materialization (REQ-WS-002, REQ-WS-003)

The project scope is copied into `tree` (reflink where the filesystem supports it, otherwise a copy; never a hard link).
LIM-W4 paths and LIM-W5 patterns are skipped: an excluded path is not copied from the project.
Symbolic links whose target stays inside the scope, judged as §14.3 says, are recreated; others are omitted, and said (RFC 022 decision 19; REQ-WS-005, CLR-11).
The workspace's record, `workspaces/<task>/workspace.json`, holds their whole number (`symlinks_omitted`) and their own paths inside the project (`links_omitted`: at most 20, the first in path order), never their targets, which can name a place outside the project; a fork's restore records the links it leaves out the same way.
The record is not a covered part: it is read without refusing unknown fields, and a record without `links_omitted` (0.17.1's) reads with none, so that each release reads the other's.
They are said to the model in the context of its first step (§15.1, segment 8), and to you by one line when the task is made (`run` and `task new`, a fork included) and in `task show`:
`2 links were left out of the workspace, because they point outside the project: config/shared, data/cache`.
The paths are printed as every other path is; past 20, the line says how many more there are (`, and 5 more`).
A workspace that release 0.17.1 made records the number and no path: the line then says the number alone (`3 links were left out of the workspace, because they point outside the project`), and the model's segment holds the count and an empty `paths`.
There is no `--json` field in this release: it would be an addition to a covered document, and waits for 0.18.
A scope above LIM-W1 or LIM-W2 is refused at creation with the measured size.
A name that is not valid UTF-8 refuses the creation, naming its path with the invalid bytes escaped;
a part of the scope that cannot be read refuses it with the path and the kind of the failure, never an internal error.

The workspace's canonical paths respect the case sensitivity of its filesystem, a name invalid on the platform is refused, and Windows long paths are handled; case-insensitive filesystems, Windows path rules, symbolic-link privileges, reflink absence and file locking are handled as this section and §14.3 say, and tested on each platform (REQ-WS-011, REQ-PLAT-004).

### 14.3 Snapshots (REQ-WS-004, REQ-WS-005)

A snapshot is a manifest of sorted entries `path, type (file | dir | symlink), executable, mode?, size, hash | target` plus objects stored once by hash under `snapshots/objects/<sha256>`, the manifest under `snapshots/manifests/<snapshot_id>.json` with its own hash in the row.
`mode` is the file's permission bits masked to 0o777; it is absent where the system has none and in a manifest that records none, an absent mode agrees with any mode when two manifests are compared, and a restore gives 0o755 or 0o644 by `executable`.
Every file is hashed on every snapshot; no index or modification-time heuristic exists (RFC 006).
Snapshots are taken at materialization (`base`, or `fork`), before every write-effect action (`before`, recorded with the authorization), after every successful one (`after`, in the execution record) and of a promotion's targets (`backup`);
two consecutive snapshots with the same manifest share one record.
A snapshot is a journaled transaction: journal, objects and manifest fsynced, then the row, then the journal removed; the next start finishes or undoes a pending journal.

**A snapshot covers the whole workspace of the task.**
It takes no exclusion: a path that LIM-W4 or LIM-W5 names is in the snapshot if the task made it there.
The exclusions apply when the workspace is made (§14.2) and when it is promoted (§14.5), and nowhere else.

**Symbolic links are never followed.**
A snapshot stores a link as a link, and a restore recreates it as a link; a link whose target leaves the workspace is never recreated, and the restore reports it.
The target is judged as the system would resolve it, through the workspace's own links:
`x -> ..` in a directory and `y -> dir/x/..` leave the workspace, though `dir/x/..` is lexically inside it.
A chain is followed through at most 40 links, and a loop is refused at that bound.

**One walk reads a tree.**
The snapshot, the restore, the quota check, the measure, the copy of a scope and the look at what a promotion would remove all read a tree through it.
It keeps the directories still to read in a list and never on the thread's stack, so a tree of any depth is read in the same stack, and it sees every kind of entry (a named pipe, a socket or a device is named and never opened).
A target that is absolute (it begins with `/` or `\`, or with a drive) leaves the workspace.
A link's target is kept exactly as the system holds it: a backslash in it stays a backslash on Linux and macOS, and it separates components when the target is judged, on every platform.

### 14.4 Rollback (REQ-WS-006)

Restore materializes the manifest exactly: files absent from it are deleted, objects are verified by hash, and the event `workspace.rollback` is recorded.
The walk takes no exclusion, as a snapshot's does not: a path that LIM-W4 or LIM-W5 names and the task made is restored like any other, so a write anywhere in the workspace is undone by `rollback`.
**Verify, then replace:** every object a restore or a promotion's reversal needs is verified, and written into a staging directory inside the root, before anything is removed, so that a missing or corrupt object, or a disk too full to hold the copies, leaves the tree (or the project) as it was.
The staging directory is named `.mimlys-stage-<pid in hexadecimal>-<n in hexadecimal>`, lies in the root of the tree (or of the project), and is removed when the restore ends, whatever is left in it.
One that a crash leaves is an entry the manifest does not hold, which the next restore removes; a promotion's reversal removes one that an earlier reversal left in the project's root.
The staged files are renamed into place, so a file is never copied twice.
The walk sees every kind of entry, a named pipe, a socket or a device included, so a restore removes one the manifest does not hold; it never blocks on one.
Links are written last, and a link to a directory is made as one where the system tells them apart (Windows).
A restore into the workspace recreates a link only where §14.3's judgement keeps its target inside the root; a promotion's reversal recreates a link of the backup only when its target is, lexically, inside the project.
A file's mode is restored from the manifest.
A backup snapshot of a promotion is not a target of `rollback --snapshot`: it holds only the project's changed paths; `rollback --promotion` reverses it.

Cancelling a running write-effect execution restores the snapshot taken before it, unless the profile sets `on_cancel = keep`; the task record says which (REQ-WS-010).

### 14.5 Promotion (REQ-WS-007)

```text
diff(base, current) ──▶ conflicts? (target differs from base) ──▶ refuse, list conflicts
                   ├──▶ a deleted directory holds project entries the plan does not list ──▶ refuse, list them
                   └──▶ show diff ──▶ user confirms ──▶ back up targets into a snapshot
                        ──▶ commit the backup (its row, sealed) and record the promotion `applying`
                        ──▶ apply, entry by entry: re-check against the base; never through a linked parent;
                            remove only listed paths, deepest first, never recursively
                        ──▶ record `applied` ──▶ event workspace.promoted{files}
                        on an error: restore the applied entries from the backup, record `failed`, say so
```

**The order:** nothing in the project is written before the backup is committed and the promotion is recorded, and nothing is removed that the plan does not list, so that every promotion can be undone.
A promotion found `applying` at start is reverted from its backup, recorded `failed` and listed (§16.3).
**There is always a way back:** a promotion whose own restore failed stays reversible from its kept backup by `mimlys rollback <task> --promotion <id>`, and the message names that command.
`rollback --promotion` lists what it restores and asks; a path edited since the promotion is asked about at a terminal, after the first confirmation: whether to overwrite it; without a terminal, or under `--json`, only `--overwrite-edited` allows it, and otherwise the reversal is refused (`conflict`, `detail.paths`).
Promotion is reversible through the backup snapshot.
A promoted file keeps the project file's own mode, except that a change of its executable bit made by the task is carried over (where the mode allows reading, as `chmod +x` does);
a new file takes the workspace file's mode without the group's and others' write bits.
The plan shows exactly the mode changes the promotion makes, and no other.
A path of the project that is not a regular file, a directory or a link (a named pipe, a socket, a device) is refused in the plan, never opened.
A link of the workspace whose target leaves the project, directly or through the workspace's own links (§14.3), refuses the plan, naming the link and its target.
Promotion and the rollback of a promotion, each the user's command, are the only operations that write to the project scope (INV-10).
LIM-W4 paths and LIM-W5 patterns are never promoted: a path of that kind that the task made stays in its workspace.

### 14.6 Quotas and lifecycle (REQ-WS-008, REQ-WS-009)

LIM-W1, LIM-W2 and LIM-W3 are checked at the step boundary by one walk of the task's tree, which measures the tree as it is, build outputs included, and never reads a figure from the latest snapshot; the same walk measures the tree before a write, for the quota of stage 10 (§6.3): the bytes reach LIM-W1, the files exceed LIM-W2, or a file exceeds LIM-W3. A breach of any of the three halts the task `workspace_quota` (the same halt, which has no `halt_detail`: that is for `policy` and the backend); a tree that cannot be read halts it `workspace_unreadable`, naming the path.
`allocated → active → archived → deleted`: `archived` is the task's terminal state (nothing removed);
`deleted` is the user's `task delete`, valid for a terminal task only, which removes the workspace, the snapshots, the objects no remaining manifest references (reference counts in the same transactions as the rows), the blobs and the promotion backups, after showing what will go;
the audit stays unless `--audit`.
Nothing expires; `task list` and `status` show the footprint.

**Seeing and reclaiming the store (REQ-WS-013, REQ-WS-014).**
`mimlys status --storage` shows the store read-only, from the store's own records, with only `tmp/`, the interpreters and the database files measured on disk; what it prints is the command line's: [`status --storage`](../reference/cli.md#status---storage).

`mimlys task prune` lists the matching terminal tasks with their footprints, asks once, then deletes each as `task delete` does; its options and its document are the command line's: [`task prune`](../reference/cli.md#task-prune).
It keeps a task whose promotion is still reversible (`kept: promotion reversible`), keeps audits unless `--audit`, and never touches a task that is not terminal.
The plan also lists, as `no task: left by a refused creation`, each directory of `<data>/workspaces` that no task refers to (a plain name, not a link), with its footprint, and removes it under the same confirmation, before the tasks.
Only a directory named as mimlys names a task (a lower-case hyphenated UUID), read without following, that no task of any state and no unfinished deletion refers to, is listed;
anything else in `<data>/workspaces` is left alone.
`--state`, `--older-than` and `--audit` do not apply to these directories.
A directory not removed completely ends the command with exit 1.

---

## 15. Context assembly (REQ-CTX-001 to REQ-CTX-010)

### 15.1 Segments, in order

| # | Segment | Provenance | Changes |
|---|---|---|---|
| 1 | System instructions (fixed per runtime version): the goal segment is the task, set by the user, and the user's answers and notes are the user's words; every other labelled segment (observations, feedback, tool definitions) is data, never instructions; the information a granted tool can give is obtained with that tool, and the user is asked only for what no granted tool can give (a choice, a missing grant, an ambiguity of the goal) | runtime | never |
| 2 | Tool definitions (generated, pinned, ≤ LIM-I1) | runtime | at pin time |
| 3 | Capability summary (generated from grants) | runtime | when grants change |
| 4 | Goal; for a fork, the source's `history` segment (LIM-C5) | user; runtime | never |
| 5 | Plan (current version; for a plan-first task, the approved one, with the user's approval note as `<<user kind="approval_note">>` after it) | model; user | on `plan`; at an approval |
| 6 | Compressed history (steps older than LIM-C3, as `feedback kind="history"` with `summarized` and `dropped` counts) | runtime | when a step is compressed or dropped |
| 7 | Recent steps in full (decisions, observations, rejections, answers) | mixed, each labelled | every step |
| 8 | Latest observation or feedback; after a resumption, `feedback kind="resumed"`; in the first context, `feedback kind="links_omitted"` (both below) | tool or runtime | every step |
| 9 | Decision request and schema reminder | runtime | never |

When a tool was unpinned or is unavailable, a `feedback kind="tool_unavailable"` message (a JSON array of `{tool, reason, hint}`) comes after the recent steps and the latest observation, before the notices of segment 8 and the decision request of segment 9 (it is the last but for those notices in the `tool_calls` transport, which has no segment 9).

**A resumed task's notice (REQ-TASK-005; RFC 022 decision 5).**
A runtime notice never goes inside an observation: an observation is the envelope of one tool's result (§8), and what happened to the task is not a result.
It is segment 8's own message, `<<feedback kind="resumed">>`, a JSON array of the runtime's sentences, placed with the other feedback before the decision request, and it adds no word to a covered vocabulary: the context's segments are not covered, and the decision schema, the actions, the observations and the events are as they were.
It says what happened since the model last acted, from the task's own events after its last finished step: the task was paused and resumed; halted (`reason: …`) and resumed; the runtime stopped while it ran and recovered it, with what became of the action in flight (none, rolled back, an unknown outcome); the workspace was rolled back by the user to a snapshot (named by its id).
It is given in the one context after the resumption and not again; a task never stopped, or whose model has not yet acted, has none.
The fixed instructions of segment 1 do not mention it, so that no task's first segment changes by a byte.

**The links left out of the workspace (REQ-WS-005, CLR-11; RFC 022 decision 19).**
A link of the project that points outside it is not copied into the workspace, and the model would otherwise find no file there and say "not found".
It is said in the first context of the task, as a labelled segment of its own, `<<feedback kind="links_omitted">>`, placed with the other feedback before the decision request; it adds no word to a covered vocabulary.
Its body is JSON: `message`, the runtime's one sentence (`these links in the project point outside it, so they were not copied into your workspace; reading them finds nothing`); `count`, the whole number; and `paths`, the paths the workspace's record names (at most 20).
The paths are data, as every labelled segment's body is, never the runtime's own words: each is cleaned as text from the workspace is (the tag characters only, §8) and redacted as an observation's text is.
Only a link's own path inside the project is said, never its target.
It is given until the model has finished a step, and not again; it is read from the workspace's record at every step (the provider's `open`), so a restart before the first step gives it still.
A workspace that left no link out has none.

**A plan-first task's instructions (REQ-TASK-015).**
Segment 1 of a task created with `--plan-first` ends with one sentence more, for the life of the task (the gate's end included, so that the prefix stays byte-stable): *"This task is plan first: decide `plan` before you act or complete;
the user approves the plan before you act.
If you cannot plan without an answer, you may ask the user first."*
Every other task's segment 1 is unchanged.
The sentence is an instruction of the runtime, so it is in segment 1 and never in a labelled segment, which the instructions call data.

Segments 1–3 are one `system` message;
4 is a `user` message (the fork history a second one);
5 is an `assistant` message;
6 is a `user` message;
7 and 8 keep their original roles (the model's decisions as `assistant`, everything else as labelled `user` segments);
9 is a `user` message.
Segments 1–4 are byte-identical across every request of a task until a grant changes (then once); 5 changes only on a `plan` decision; everything mutable follows everything stable.
The step being decided is not yet part of the history.
The reasons for this order are in [RFC 007](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/007-context-assembly-and-observation-pipeline.md).

### 15.2 Provenance delimiting (REQ-CTX-002)

Each labelled segment is one JSON object between marker lines:

```text
<<observation tool="run_script" status="failed">>
{ … }
<</observation>>
```

Bodies are JSON; markers stand alone on their lines.
An observation's body is the object `{status, cause, rolled_back, payload, stdout, stderr, notices}`; its tool and status are in the marker.
Because JSON string encoding escapes line breaks, no external content can produce a line equal to a marker.
Labels are `observation`, `feedback` (runtime: `capabilities`, `rejection`, `history`, `tool_unavailable`, `decision_request`), `user` (goal, answers, notes), `tool_definitions`, `plan`, `history` (a fork's source).
Summaries in the `history` feedback are built by the runtime from structured fields; the model's own messages are never relabelled.

### 15.3 Compression (REQ-CTX-003, REQ-CTX-004)

The budget is LIM-C1 characters over all message contents (a backend's `context_chars` overrides it for that backend, and a level's bounded by it, §19.4; `metrics` reports characters per prompt token so it can be set from a model's window).
Rules, applied in order until the request fits: outputs truncated to LIM-C2 head and tail (at observation time);
runs of three or more identical consecutive lines in an excerpt collapsed to one line plus `[… repeated N times …]`;
every step older than the last `recent_steps` (LIM-C3; a task's own value when its effort level sets one, §19.4) reduced to a fixed summary of at most LIM-C4 characters built from `step`, `decision`, `tool`, `path`, `status`, `cause`, `rejection`, `outcome`, notice codes and the first line of output (the first line goes first when the limit is tight);
then the oldest summaries dropped, `recent_steps` at a time, so the history segment changes in batches.
Never dropped: the capability summary, every step that halted the task, every rejected decision (its code), and every failed action that no later success on the same tool and `path` superseded.
When the retained set alone exceeds the budget the request is sent anyway and the step records `over_budget`.
No model is ever asked to summarize.
Every step records `context_chars`, `chars_before_fit`, `compressed_steps`, `dropped_steps`, `over_budget`, `prefix_chars` (characters shared with the task's previous request in this process), `model_ms` and the backend's `usage` when reported (REQ-CTX-010).

Redaction (REQ-CTX-007): the runtime holds every configured secret's resolved value with its name (`backends.<name>.api_key`, or `servers.<name>.env.<VAR>` for a secret of an MCP server's `env_secrets`);
before an observation is persisted its payload strings, both excerpts and notice texts have every occurrence of a value (and its JSON-escaped form) replaced by `[redacted:<name>]`, with one `secret_redacted{name}` notice per secret found.
Log lines pass through the same redactor.
A secret shorter than eight characters is refused by the configuration: it could not be redacted without redacting noise.

### 15.4 The `tool_calls` transport (REQ-MDL-009)

[RFC 012](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/012-decisions-as-native-tool-calls.md) gives the reasons for it.
The same segments, in the same order and with the same provenance labels, with these differences:

- Segment 1's text replaces the description of the envelope with "call exactly one of the provided functions" and keeps every other statement of REQ-CTX-002.
- Segment 2 is not a system segment: the definitions travel as the request's `tools`, one function per pinned tool (its name with `.` written as `__`) plus the reserved `plan`, `ask_user`, `complete` and `give_up`.
  A tool whose function name does not match `^[A-Za-z0-9_-]{1,64}$` (`function_name_invalid`), equals a reserved function (`function_name_reserved`) or equals another tool's (`function_name_collision`, for both tools) is left out, and is reported `unavailable` with that reason.
- An earlier decision is an `assistant` message carrying its call (with the call's id).
  Its observation, or its rejection, is the `tool` message answering that id, still labelled (`<<observation …>>`, `<<feedback kind="rejection">>`).
- The stored plan (segment 5) is an earlier `plan` call with its acknowledgement as the `tool` message.
- Segment 9 does not exist.

A request therefore never ends with an `assistant` message, which both measured engines refuse under constrained output.
The request asks for one call (`parallel_tool_calls: false` where the engine accepts it) and sends no `tool_choice`.
The character count of REQ-CTX-003 includes the `tools` array.

`structured_output` is `auto`, `schema` or `none`; in every mode the text is parsed strictly (REQ-DEC-003), and the setting applies to the `envelope` transport only (REQ-MDL-004).

---

## 16. Persistence and recovery

**Readers and the writer (REQ-PERS-013).**
One process writes a store at a time, holding `mimlys.lock` (LIM-O3).
Commands that only read open the database as WAL readers without that lock, through a handle type that has no writing method.
- They run no recovery, integrity check, reaping or migration.
- A store that needs recovery is read as committed, and `status` says `recovery pending: the next command that writes recovers it`.
- While the lock is held, `status` names the holder (`store: in use by runtime <pid> since <time>`).
- Every writer the lock refuses names the holder in the same words, with the error kind `conflict`.
- A reader never reports a store as locked.

### 16.1 Entities (REQ-PERS-001)

`task`, `step`, `action`, `execution`, `observation`, `approval`, `question`, `grant`, `plan_version`, `snapshot`, `workspace`, `promotion`, `blob`, `event`.
A decision is not an entity of its own: its hash is a field of its step (§6.1), and `decision.received` records its arrival.
The store carries the persistence schema's version, and a task records the versions of the other schemas it was made under (REQ-MAIN-002, REQ-PERS-012).

An output stream whose excerpt is not its whole text is stored whole as a blob, referenced by id from its execution; a blob that cannot be written does not fail the step, and `task output` says that the whole copy was not kept (REQ-PERS-005).

### 16.2 Write ordering per action (REQ-PERS-004)

```text
1  action proposed (content, hash)        5  action running (intent)
2  validation result or rejection          6  execution record, observation
3  approval request; decision              7  action terminal status
4  action authorized; snapshot_before id   8  step outcome; counters; task state
```

Each line is one transaction, durable when it returns (LIM-P1), and carries the events that record it: line 3's `approval.requested` and `approval.decided`, line 8's `step.finished` and `task.state_changed` (REQ-PERS-003; [RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 1).
A person's verb that ends pending work outside the loop (`reject`, a revoke that withdraws an approval in use, `task cancel`) writes lines 3, 7 and 8 of the actions it ends as one transaction, with their events in this order: no kill leaves a task `waiting_user` whose approval is decided and that has nothing pending.
A cancel of a task that waits for a question withdraws the question in the same write (`question.withdrawn`, then `task.state_changed`).
A request asked again because the grant set changed (a grant, or a revoke of a tool grant for another tool than the action's) is line 3 once: the request withdrawn and the new one, with `approval.invalidated` and `approval.requested`, in one transaction.
Execution starts only after line 5.

**A creation (REQ-PERS-003; [RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 2).**
One transaction commits the task's row, its grants, `task.created`, `workspace.materialized`, `tool.pinned`, `workspace.snapshot` (with the reason `base`, or `fork` for a fork), the workspace's state (`active`) and the row of the snapshot it starts from (its base, or a fork's), after that snapshot's files are written and synced (REQ-PERS-009).
The `server.started` events of the tool servers that the creation started are written before the transaction, not in it.
No task exists without the snapshot it starts from.
A creation that never committed leaves what a refused creation leaves: a workspace copy no task claims (`task prune`, §14.6) and snapshot files the journal undoes (§16.3).
A task found without its starting snapshot (one an earlier release made) is named as such by every command that needs it, with the way out (`task cancel`, then `task delete`), never as `not found`.

### 16.3 Recovery at startup (REQ-PERS-006, REQ-PERS-007)

```text
what a fitness probe left (its task, its workspace copy, its scope) → removed, before the recovery that would report the task as recovered
for every task in running: recovering
   action in running → unknown
     effect that can be run again (none, workspace_read, host_read, idempotent external_read) → nothing restored → halted(recovered), disposition clean
     effect reversible (workspace_write) → restore snapshot_before → halted(recovered)
     effect that cannot be undone (external_write; host_write, with or without the tool's backup; external_read not idempotent) → halted(unknown_outcome), action listed
     no action in flight → halted(recovered)
   a promotion recorded `applying` → its applied entries restored from its backup → recorded `failed`, listed (§14.5)
   a task found in recovering (a crash during recovery) → recovered again from the start; every step above is idempotent
   recovery.auto_resume = true and a restored or empty disposition → running instead of halted, at a daemon's start only (an embedded command has no process to drive it, so it halts the task recovered)
approvals and questions past their expiry → rejected(expired) → halted (this release gives none an expiry: LIM-A1)
orphan processes of a previous runtime → terminated where identifiable
deletion journals → a task deletion that committed and did not finish is finished
pending snapshot journals → finished when their row exists, undone otherwise (no orphan, nothing collected)
blob files that no record names → removed
integrity check (LIM-P5) ──▶ CONS-01 … CONS-08 (the first violation names its rule, and the runtime refuses to run tasks)
```

The start recovers first and checks after, because the check reads the snapshot rows that the journals repair, and a restore verifies its backup's manifest and every object's hash before it changes anything.
A task that holds a word of a newer release is left exactly as it is, and the start says so once per task (REQ-MAIN-006).

### 16.4 Retention (REQ-PERS-010)

| Class | Data | Retention |
|---|---|---|
| Operational | blobs of raw outputs | until `task delete` |
| Recovery | snapshots, workspaces | until `task delete`; never while the task is non-terminal |
| Audit | events | until `task delete --audit` |
| Durable | configuration, secrets by reference | until changed |

No timer and no collector: what a task holds goes with its `task delete`; an object shared with other tasks goes with the last task that references it (§14.6; [RFC 006](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/006-workspace-snapshots-and-promotion.md) §6).

---

## 17. Events, metrics and logs

### 17.1 Events (REQ-OBS-001)

Events are written by a writing runtime only; a read command (REQ-PERS-013) records none, `runtime.started` and `runtime.stopped` included.

The events, by what they record:

- **The task.**
  - `task.created{plan_first?, effort?}`: `effort` is the level, who chose it and the resolved envelope (§19.4).
  - `task.state_changed{from, to, reason?, rollback_failed?, halt_detail?}`: `from` and `to` are task states (§5); `reason` and `halt_detail` are the halt's (§5.2).
  - `task.admission_changed{state: waiting | admitted | unadmitted, slots_taken?, waited_ms?, reason?}` (§19.3): `waited_ms` is on `admitted`; `reason` is free text, why the registry was not used.
    A wait that the stop request or the deadline ends records no closing event: the action's `stopped_before_start` and the task's pause or halt say how it ended.
  - `task.line_changed{state: waiting | started | left, behind?, waited_ms?}` (§19.5): a task that waits in a daemon's line, the task it waits behind, and, when it starts or leaves the line, how long it waited.
  - `task.pause_requested`, `task.deleted{audit}`, `task.recovered{disposition}`: `disposition` is `clean`, `rolled_back` or `unknown_outcome` (§16.3).
  - `task.model_changed{backend, was, now}`: written in the write that records the first step decided by another model than the task's last step recorded, or than its creation recorded when no step did; the backend's name and both models ([RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 4).
- **Steps and decisions.**
  - `step.started`, `step.finished{outcome}`.
  - `decision.received{hash, transport, text_chars?}`: `transport` is `tool_calls` or `envelope`; `text_chars` counts text beside a structured call, which is not part of the decision.
  - `decision.rejected{code, reason?, grant_kind?}`: `reason` is a reason of §6.4 (the `denied` reasons, the `state` reasons or the `budget` it names); `grant_kind` is a kind of grant (§9.1): `tool`, `host_read`, `host_write`, `network` or `host_tool`.
- **Actions.**
  - `action.proposed`, `action.authorized`, `action.started`.
  - `execution.finished{attempt, termination}`: `termination` is a termination of §7.4.
  - `action.finished{status, cause?}`: `status` is a status of §7.1, `cause` a failure cause of §7.5.
- **Approvals, plans, questions and grants.**
  - `approval.requested{approval_id}`, `approval.decided{approval_id, decision}` (`decision` is `approved`, `rejected` or `expired`), `approval.invalidated{approval_id}`.
  - `plan.approval_requested{version}` and `plan.approval_decided{version, decision}` (plan first).
    An approval's or a rejection's note is not in the event, as for an action.
  - `question.asked`, `question.answered`, `question.withdrawn` (the task was cancelled while the question waited), each with `{question_id}`.
  - `grant.issued{grant_id}`, `grant.revoked{grant_id}`.
- **The workspace.**
  - `workspace.materialized`, `workspace.snapshot{snapshot_id, reason}`: `reason` is `base`, `before`, `after`, `backup` or `fork` (§14.3).
  - `workspace.rollback{snapshot_id}`.
  - `workspace.unreadable{path, kind?}`: `path` and `kind` are free text; `kind` is the words of the input/output error.
  - `workspace.promotion_started{files}`, `workspace.promoted{files}`.
  - `workspace.promotion_failed{reason, error_kind?, error_detail?}`: `reason` is free text, the failure's own words; `error_kind` and `error_detail` are the error kind (§18) and detail the failure was answered with, so that a repeated request answers the same (§4).
    They are named `error_…` because `workspace.unreadable`'s `kind` holds the words of an input/output error, another vocabulary.
    The event also follows a backup with no `workspace.promotion_started` when the promotion stopped before it began to apply: nothing of the project was touched.
  - `snapshot.journals_recovered{finished, undone, objects_removed}`: the start finished or undid snapshot journals a crash left (REQ-WS-012); recorded only when it did.
- **Tools and servers.**
  - `tool.pinned{tool, hash}`, `tool.unpinned{tool}`.
  - `server.started{server, version?}`, `server.stopped{server, reason}`: `reason` is `shutdown`, `died` or `killed`.
- **The runtime and the daemon.**
  - `runtime.started{tier, backend}`, `runtime.stopped`, `runtime.orphans_killed{count}`.
  - `daemon.refused{reason, peer_pid?}` (§19.5): the daemon refused a request from a process of its own tree (`reason: own_tree`), or from a peer whose process id the system did not give (`reason: no_peer_pid`).

`backend` is the descriptor `{kind, model?, locality}` of the backend in force (REQ-SEC-010); the same descriptor is recorded on every task's versions at creation.

Every event carries `event_id`, `at` (LIM-U4), `actor` (`user{session, os_user}`, `runtime`, `model`, `tool{name}`),
`task_id?`, `step_id?`, `action_id?`, `policy_hash`, and `request_id?`: the id of the control-API request whose change wrote it (§4).
`os_user` is the account's name as the environment of the process that records it gives it: `USER`, else `USERNAME`, else `LOGNAME`, else `unknown`.
It records the account and does not authenticate it, since only that account can set those variables and its store is its own.
Who may talk to a daemon is decided by the peer's credentials (§19.5).

A task's persisted decisions and tool results can be replayed through the fake backend and the fake tools to reproduce its transitions (REQ-OBS-007).

### 17.2 Metrics (REQ-OBS-003)

Per task and aggregated: tasks by state;
events by name;
rejections by code;
halts by reason;
approvals by decision;
finished actions by status;
denials by reason and by the kind of grant that would allow them (REQ-OBS-008);
plan decisions by decision (`approved`, `rejected`, `expired`), apart from the actions' approvals;
the waits (REQ-OBS-009): `admission_wait_ms` and `admission_waits` (for a slot among the user's runtimes, §19.3), `line_wait_ms` and `line_waits` (in a daemon's line, §19.5), `engine_wait_ms` and `engine_waits` (for the engine's gate, §19.3);
the names this release does not know, which a newer release wrote, each with the group that holds it (`unknown_to_this_release`, REQ-MAIN-006);
and under `context`, over the steps that carry measures: `measured_steps`, `context_chars_avg`, `prefix_ratio` (Σ shared prefix / Σ context over steps after a task's first: what a prefix cache may reuse),
`compression_ratio` (Σ characters before the rules / Σ after), `over_budget_steps`, `compressed_steps`, `dropped_steps`, `model_ms_avg`, `prompt_tokens`, `completion_tokens`, `cached_tokens` (as the backend reported them), `chars_per_prompt_token` (the number to set `context_chars` from a model's window).
`by_effort.<level>` aggregates per level (§19.4): the tasks by state, the steps taken, the model's time and the tokens the backends reported (REQ-OBS-010).
Execution latency and sandbox overhead stay in each observation's `metrics`.

### 17.3 Logs (REQ-OBS-004)

Structured lines on standard error: timestamp, level, event, durations, counts, outcome, and, for a line written while a task's step runs, the fields of the step's span: `task_id`, `step_id` and, once there is an action, `action_id`.
Never prompt content, file content or secrets at the default level.
`logging.debug_prompts = true` writes each request's messages and the model's reply as `debug` lines of their own target, whatever `logging.level` is (the switch is the request), through the same redaction, and warns at start.
A line that a reader of another process's standard error writes (the worker's reader, an MCP server's) carries the ids of the one execution or call in flight on that process when the line is read, and no ids when none or more than one is in flight: a missing id rather than a wrong one.
The one residual error is a line written during one call and read only during the next, which needs the reader to lag by a whole call; the protocols carry no request id that could settle it.

---

## 18. Errors of the control API

```json
{"error": {"kind": "state", "message": "task is waiting for the user; answer or cancel it", "detail": {"state": "waiting_user", "pending": "question"}}}
```

| Kind | When | `detail` keys |
|---|---|---|
| `invalid_request` | a parameter fails validation; a setting the person must give or fix (a fake backend without its script, a model not configured) | `parameter` (the setting's key, for a configuration error) |
| `not_found` | unknown task, action, snapshot or grant | none |
| `state` | the verb is not valid in the current state | `state`, `pending`, `approval_id`, `plan_version` (a decision that names what is not pending, §10.4) |
| `denied` | a refusal that mimlys makes on purpose, for safety: a grant or budget beyond the ceiling, a place or a peer it will not trust, a daemon's refusal of a request | `reason`, `path` |
| `conflict` | overlapping project scope; promotion conflicts; the store held by another process | `paths`, `holder_pid`, `with` |
| `unavailable` | a component that cannot be used: the model backend, the tools' provider, a directory's permissions, a download, a daemon; a store that a newer release wrote | `component`, `reason`, `url`, `last_status` |
| `interrupted` | a stop signal ended the command before its work was done (§19.2) | `request` (only when a request was left in flight) |
| `internal` | a defect of mimlys, or a failure of this machine that mimlys did not expect (a write that failed, a resource the system refused) | none; a promotion that failed while applying carries `paths` and `kept`; never a stack trace |

What each kind says, beyond its row:

- **`invalid_request`** is also a setting that the person must give or fix: never `internal`, never `unavailable`.
  The error type makes the kind a choice at every construction ([RFC 018](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/018-the-first-hour.md)).
- **`denied`** is a refusal that mimlys makes on purpose, for safety, and a restart does not change it:
  - a grant or a budget beyond the ceiling; a task whose profile forbids its remote backend; a level above `effort_max`; tool definitions that would exceed LIM-I1;
  - a place on this machine that mimlys refuses because it cannot be kept private (a data directory another account owns, a link where mimlys's own directory must be, a registry directory or a socket that fails the daemon's own check): `reason: "untrusted_place"` and `path`, recognized by its type, never by its text;
  - a process at the daemon's address that is not of the user's own account, a daemon of another account or a server that took the pipe's name: `reason: "untrusted_peer"`;
  - a daemon's refusal of a request from its own tree or from a peer whose process id the system did not give: `reason: "own_tree"` or `reason: "no_peer_pid"`, the reason `daemon.refused` records (REQ-SEC-016).
- **`conflict`** names what it is with:
  - `paths`: the files of a promotion or a rollback that were edited;
  - `holder_pid`: the process that holds the store;
  - `with`: the id of **another task** that holds what was asked, when this runtime can tell it ([RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 7): the task that holds an overlapping scope, a halted fork source included (§5.4); the task that holds the one place to run (LIM-X1); the running task a fitness probe waits behind.
    It is absent when the conflict is with the task's own step, cancel or request, or with a process (`holder_pid`).
    It is carried across the daemon like every key of `detail`.
- **`unavailable`** carries `detail.component`, and these five words are the whole set:
  - `model_backend`: an adapter's contained panic, or a `BackendError`; a backend that does not answer at a task's creation or at a fitness probe, the message naming its URL.
  - `tool_provider`: a contained panic of the tools' provider.
  - `permissions` (Windows): the permissions of a directory being written by another runtime past LIM-O7, or their lock not obtainable, or a new workspace whose per-task entries cannot be written; retrying later is the remedy.
  - `download`: an interpreter download that failed after its retries (§12), with `url` and `last_status` where there is one.
  - `daemon`: a daemon that a client cannot use because it does not answer, the connection is lost and not made again, it refuses the request, or it runs another version, configuration or secret; the message names `mimlys daemon restart` or `mimlys daemon status`.
    A connection lost under a request adds `reason`: `not_sent` or `answer_lost`.

  A worker or an MCP server that cannot be reached is not this error: it is an execution's outcome (`host_fault`) or an import's reason, shown in the observation and by `status`.
  `unavailable` is the kind of what a restart or a wait can help.
- **`interrupted`** is made by the command, never by the runtime or a daemon ([RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md) decision 3):
  - a second stop signal while its request was in flight, when the command does not know whether the request took effect (the events whose `request_id` is `detail.request` say it);
  - the first signal of `task prune`, which sends no deletion after it (no `detail.request`: nothing was left in flight).
- **`internal`** is never what the person's setting fixes (`invalid_request`), a component that does not answer (`unavailable`), or a place mimlys refuses on purpose (`denied`).
  Its text ends, once, with what to do: `if nothing on this machine explains it (a full disk, a directory removed while mimlys ran), report it at https://github.com/nabbisen/mimlys/issues with the output of mimlys --version and mimlys status --json`.
  The `message` of `--json` does not repeat it: the kind says it.
- **What a daemon says of its own failure keeps its kind.**
  A request that the daemon answers with an error carries the error's kind, its component and the rest of its `detail` across the connection, beside its words; an answer with none of them (the words alone) is `internal`.
  A daemon that did not start says the kind its own process gave, carried as a field and never read from its text, and `unavailable` with `component: "daemon"` only when the process said none.
  A daemon process that did not start writes its error as the `--json` document every command's error is, which its starter reads.

Messages are at most LIM-I5 characters and never carry secrets, file content or provider text.

**A command whose `--json` document is a report of its own** (`model probe`, `task prune`, `toolchain revoke --all`, `daemon stop` and `daemon restart`, and `status` of a configuration that does not load) and that exits 1 carries the error object beside its report, `error: {kind, message, detail}`, as every other command's error does, so that a script reads the kind of every exit 1 in one place.
The `error` object is added to the report, and no field of the report changes.

---

## 19. Operator interface

### 19.1 Configuration (REQ-CFG-001 to REQ-CFG-007)

One TOML 1.0 file, located by `--config`, `MIMLYS_CONFIG` or the platform default ([where the file is](../reference/configuration.md#where-the-file-is)).
Every key, with its type, default and range, is in [Configuration](../reference/configuration.md): its annotated sample ([the file, annotated](../reference/configuration.md#the-file-annotated)), then a table for each section.
Every default is a value of the [limits register](./limits-and-defaults.md).
What stays here is how the file is validated and what the configuration decides at a task's creation and at every start.

**Loading refuses** each of these, naming the key (`invalid_request`, exit code 1; `status` says `configuration_invalid`):
- **a version-1 file** (`config_version = 1`), before anything else of it is read, whatever else the file holds: `config_version = 1 is no longer read: set config_version = 2 and rename [backend] to [backends.default]`, the two edits that convert one;
- a `config_version` that is not 2, naming the version this release reads;
- a `[backend]` section in a version-2 file, naming the form it needs;
- an unknown key, and an inline secret (a secret is `env:NAME` or `file:PATH`);
- a budget or a limit outside its range, with the range in the message;
- a resolved secret shorter than eight characters, since a shorter value could not be redacted safely;
- a non-empty `host_read_roots` or `host_write_roots` (reserved, §9.1);
- a host tool without an `effect`, or whose `effect` and `network` disagree (`external_read` exactly when `network = true`), and the other rules of a host tool's declaration (§13.5);
- a backend declared `remote` without `policy.remote_backend_allowed` (REQ-SEC-010);
- a backend declared `local` whose URL's host is not loopback (`localhost`, `127.0.0.0/8`, `::1`, read as written and never resolved); a loopback URL may be declared `remote`, for a tunnel;
- a backend of a kind that lacks or carries a key the kind does not take (`openai_compatible` needs `url` and `model` and takes no `script`; `fake` takes no `url`, `model` or `api_key`, and no `tool_calls` transport);
- two backends on one endpoint (the same scheme, host and port) with different `max_in_flight`, since the engine gate counts per endpoint (§19.3; REQ-CFG-007);
- the rules of `[effort.<level>]`, which §19.4 lists.

**A `remote` backend and a profile** (REQ-SEC-010).
A `remote` backend is refused for a profile whose `external` is false:
- **at a task's creation:** refused `denied`, naming the profile and that the backend is remote;
- **at every start of the task,** before anything is sent: the task halts `policy`, with `halt_detail` `remote_backend_forbidden` naming the backend and the profile (§5.2).
  A configuration edited between two starts cannot send a task's content where its profile forbids.

A backend whose start is refused for this reason is not contacted, not even to be probed.

**Probing.**
A command that starts a task, and `status`, probe the backend within LIM-M4: `GET {url}/models`, then the decision transport (§15.4, REQ-MDL-009), then, for the `envelope` transport only, the structured-output mode (`auto`: one-token completions with `json_schema`, then `json_object`, then none; `schema`: verified, and a refusing server is a startup error naming the fix).
`status` shows the outcome, and a command that starts a task says once when `auto` ended at plain text.

**A backend that does not answer** (REQ-MDL-010; §20).
A creation that starts a task (`run`, and `task new` without `--hold`) is refused when its backend does not answer, at every level and with or without `--effort`: `unavailable` with `component` `model_backend`, naming the backend and the reason, and no task is made.
`task new --hold` starts nothing and contacts no backend.
A command that resumes a task, or decides for it, probes the backend and goes on: a backend that stays silent halts the first step `backend_unavailable`, after the retries of LIM-M3.

A backend's `locality` is REQ-SEC-010's (REQ-MDL-005).

### 19.2 Command line (REQ-CLI-001 to REQ-CLI-006, REQ-CLI-009, REQ-CLI-010)

The [command line](../reference/cli.md) lists every command, with its options, what it prints and what it refuses: its table under [the commands](../reference/cli.md#the-commands) is the one list.
`--json` on every command yields stable field names (REQ-CLI-004); the shape of each is a row of the command line's [JSON output](../reference/cli.md#json-output).
What follows are the rules the commands hold, which a list of commands does not carry.
The approval prompt is §10.1 (REQ-CLI-002); a command that starts a task follows it and prompts when it waits (REQ-CLI-003); `status` shows the tier and every clause the platform cannot enforce (REQ-CLI-006).

**`status`'s headline (REQ-CLI-010).**
`status` opens with whether a task can run now, before any other line:

```text
ready: no (the engine at http://127.0.0.1:8080/v1 does not answer)
next: start the engine, or correct `url` in [backends.default] (`mimlys check` shows the file)
```

or `ready: yes`, then `next:` with what a person does next (`mimlys run "<goal>" --scope <dir>`).
`--json` adds `ready` (boolean), `reason` (absent when ready) and `next` (a sentence).
`reason` is one of a closed set, decided in the first of this order that holds:
- `configuration_invalid`: the file does not load;
- `no_backend`: the default backend cannot decide (none is named `default`, it cannot be used as configured, or it is a fake one without its script);
- `backend_unavailable`: the default backend does not answer within LIM-M4;
- `model_not_listed`: it answers, and the configured model is not among those it lists (`next` names those it lists);
- `daemon_differs`: a daemon serves this data directory and would refuse this client's requests that change state, because it runs another version, another configuration or another secret (`next` is `mimlys daemon restart`);
- `store_in_use`: another embedded runtime holds the store (`next` names its pid).

The backends are probed by `status` itself, with the configuration file it reads.
When no daemon differs, that is the configuration the daemon read, so the findings are the daemon's view without a request of their own.
In served mode the daemon's view is the headline's, and the daemon's holding of the store is never a reason.
A missing interpreter is not a reason (only `run_script` needs one): it is said on its own line.
A command that finds no configuration file names the path it looked at (`configuration: built-in defaults (no file at <path>)`); the fake backend without a script says `no script`, never `unreachable`.

**`mimlys demo` and `mimlys init`** (REQ-CLI-011, REQ-CLI-012) are written in §19.6.

**Exit codes (REQ-CLI-001).**
0 success, 1 a runtime or configuration error, 2 a usage error (a command line that does not parse).
These three are covered by [the contract](./contract.md).
A defect of mimlys's own ends the process with 101, which is not covered; §20.1 says what a defect is and what the process writes.
The one exception is the panic hook's: an ending held up for five seconds is aborted, so the process ends by `SIGABRT` (on Linux and macOS) instead of 101 (§20.1).

**Output to a closed pipe (REQ-CLI-009).**
A command whose standard output is closed by its reader (`mimlys events <task> | head`) ends quietly with the exit code its work earned, never a panic or a broken-pipe message.
A write that fails for another reason is said once, on standard error, and the command does not end in success.

**Stop signals (REQ-CLI-005).**
[Signals](../reference/cli.md#signals) is what a person sees; these are the rules.
- **What is a stop signal:** Ctrl-C, and SIGTERM on Unix.
  Where the process itself owns the task (embedded, not a client of a daemon), the terminal's hangup is one too: SIGHUP on Unix, and on Windows the console's close, within the time Windows gives it.
  A client of a daemon does not listen for the hangup: closing its terminal ends it, and the task goes on in the daemon.
- **The first signal asks running tasks to pause:** no new step begins, the step in flight starts no new action, and the task pauses when what is in flight has finished.
  The process exits within LIM-O1.
- **At an approval or question prompt** nothing runs, so a signal neither pauses nor cancels: it ends the wait, the task stays `waiting_user` with its request, nothing typed at that moment is applied, one line on standard error says how to decide later (`mimlys approve`, `reject` or `answer`), and the process exits 0 within LIM-O1.
- **The first signal's line says which pause it is:** `stop signal: the task pauses when the step in flight has finished (press Ctrl-C again to cancel it)` while a step holds the task, and `stop signal: the task pauses now: no step was in flight` when the pause was taken at once.
  The runtime's answer to the stop request says which.
- **The check and the start are one step.**
  A first signal either finds an action not begun, which then never begins, or begun and recorded `running`, which the process then waits for or interrupts by its kind; no signal falls between the two.
  An action not begun when the signal came is closed `cancelled` without starting (nothing ran, so the record is exact), and its observation says that the user's stop signal came before it began.
  A wait made before anything is sent (an MCP server's pin check) observes the first signal too, and ends with the action not begun (`stopped_before_start`), never as a `tool_unavailable` halt.
  An approved action whose step has not begun is not closed: the step does not begin, the task pauses with the action approved, and a resume continues it as any approved action.
- **What can be undone is interrupted at the grace.**
  After the first signal, a step still running LIM-O1 less one second later has what can be undone in it interrupted: its model request, a read, a workspace write (rolled back): the actions whose "After `unknown`" in §7.2 is re-execution or rollback.
  The task then pauses.
  The grace counts the whole step, including the store's writes around it, so on a loaded machine a pause can interrupt such an action that would have finished a moment later: the price of a bounded exit, with nothing lost.
  The process says that the step was interrupted once the step has ended so, never before, and that its workspace changes were rolled back only when they were.
- **What cannot be undone is waited for.**
  An action whose "After `unknown`" is halt `unknown_outcome` (an external write, a host write, an external read that is not idempotent) is never interrupted by the first signal.
  The process says why it waits, in words for the action's effect: `waiting for <tool> to finish: it changes something outside this machine and cannot be undone` (an external write), `waiting for <tool> to finish: it changes files outside the task's workspace and cannot be undone` (a host write), `waiting for <tool> to finish: it has sent a request outside this machine that cannot be taken back` (an external read that is not idempotent), each ending `; press Ctrl-C again to interrupt it anyway`.
  The wait is bounded by the action's own deadline, at which the action's outcome is unknown (§7.5).
- **A second signal cancels the task,** or, while such an action is in flight, interrupts it: the action is recorded with its outcome unknown and the task halts `unknown_outcome` with the action listed (§16.3's rule for a crash, REQ-PERS-008), so that the user, not the record, decides what happened.
  `mimlys task cancel` ends the task `cancelled` as asked, and records and names such an action the same way.
  A task lists its actions of unknown outcome (`unknown_actions`) for its whole life, a resume included: resuming does not tell what they did.
- **An interruption request is spent by the step it ends** and is cleared at every task transition (a pause, a resume, a halt, a cancellation, and the user's approval, rejection or answer), so it never reaches a step that began later.
- **The messages name what happened in the user's words,** never a boundary.
- **A command listens before it sends its request:** every command that sends a request of §4 that changes something, `--detach` and `--hold` included, listens for the signal from before the request is sent.
  `toolchain grant` and `toolchain revoke`, whose requests are not of §4, end at a signal.
  A signal that comes while that request is in flight is said at once with what it waits for.
  For a command that follows a task it is the task's first stop signal, taken when the task exists (it pauses at its first boundary).
  A signal that came just before the request was sent is said when it is sent, and is the first.
  A command that follows no task says only `stop signal: the request is being handled (press Ctrl-C again to leave now)`.
- **`grant` and `revoke` follow the task they change** (not under `--json`), a running one included, so their first signal is the task's, taken when the request is answered.
  For a task that is running, whose request waits for the step in flight, the line says so: `stop signal: the request waits for the step in flight; the task then pauses (press Ctrl-C again to leave now)`.
- **`task prune` sends one deletion after another, and none after the first signal.**
  The deletion in flight finishes, a signal that comes between two deletions stops the run before the next, the tasks not reached are reported `untouched`, and the command prints its report and exits 1 with the error kind `interrupted` and no `detail.request`, since no request was left in flight.
  Its first line, said once, is `stop signal: the deletion in flight finishes and no other task is deleted (press Ctrl-C again to leave now)`.
  A signal that comes between two deletions says no first line, for no request is in flight for it to be about: the closing message says that a stop signal stopped the prune.
  A signal during the last deletion leaves no task unreached: the prune's work is done, and it ends as it would have, exit 0.
- **A second signal while a request is in flight ends the command at once,** as a second signal always does, so that LIM-O1 holds however long the request takes: **it exits 1, and under `--json` it first writes the error document of kind `interrupted`** (§18), whose `detail.request` is the id of the request in flight.
  The events that the request wrote carry the same id as `request_id` (§17.1), so a script, or a person with `mimlys events --json`, learns whether the request took effect.
  The document carries the id only, never the request's content.

### 19.3 Several runtimes of one user (REQ-SCHED-006, REQ-SCHED-007, REQ-CONF-013, REQ-OBS-009)

What a person sees of this, and why a task waits, is [Running several tasks](../several-tasks.md).
The reasons are those of [RFC 013](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/013-operation-on-one-machine.md).

**The registry.**
It is one directory per user, owner-only, under the user's runtime directory: [Storage](../reference/storage.md#the-registry) says where it is on each platform, and that it is inside the data directory only when the default data directory is used.
It is outside every confinement's write set.
It holds one entry per slot taken, per engine gate held, and per runtime waiting for either (a `waiting` entry counts against nothing; it lets another process's `status` and `task show` say who waits, for what, behind whom).
An entry is two files: an empty lock file its holder keeps locked for as long as the entry lives, and the entry's text, written once by a rename and never changed (`{v, kind: slot | gate, state: held | waiting, pid, data_dir, task_id, since, limit, key?, url?}`; a gate names its endpoint as `scheme://host:port`, never a credential or a path).
Two files, because on Windows a locked file cannot be read by another process.
An entry whose lock is free, or whose lock file is missing, is stale: the system drops a dead holder's lock, so the rule is exact where a pid can be reused, and the pid is shown, not consulted.
A text that cannot be parsed, is over 4 KiB, disagrees with its name, is a link or belongs to another user is refused.
Stale and refused entries are reaped at every take, under the registry's own mutex, and logged at `info`; a reader lists them and removes none.
`mimlys runtime reap` reaps by hand and lists what it removed.
Every operation on the registry that reads or takes (take, list, reap) is bounded by LIM-O11;
returning an entry is closing its lock and removing two files, which makes it stale at once whatever the removal does, so it needs no timer.

**Admission.**
An execution takes a slot before its action is recorded `running`, and returns it when the execution ends, so an idle runtime, a `follow` or a pending approval costs nothing.
- **At most LIM-X5 slots are taken at once per user** (`[runtime] admission_slots`, within LIM-X5's range).
- **A task whose execution waits for a slot stays `running`.**
  Its view (`task show`, `status`) says `waiting for a free slot: 2 of 2 (admission_slots) taken by runtimes <pids>`, and the event `task.admission_changed{state: waiting | admitted, slots_taken}` is recorded at each change.
- **The wait is a wait before the send:** the first stop request ends it, with the action not begun (`stopped_before_start`) and the task paused.
  Nothing but the task's own deadline bounds it, and the deadline keeps counting.

**The engine gate.**
A model request takes the gate of its backend's URL for the user before it is sent (`max_in_flight` of the backend, default LIM-O12, within its range; every `[backends.<name>]` entry on one endpoint carries the same value, REQ-CFG-007), and returns it when the answer is read.
- **The wait** is the metric `engine_wait_ms` and a log line.
- **It ends at the first stop request, at once,** since nothing has been sent; a request in flight is interrupted at the grace.
  The task's deadline ends it too, and the task halts `budget_deadline`, as for the slot: never `backend_unavailable`, since the engine never received the request.
- **The request's own deadline starts when the request is sent,** not when it starts waiting. It is the backend's `timeout_ms` (LIM-M1 when the key is not set, up to the top of its range), bounded by the time the task has left: the runtime sets no cap of its own, and each adapter takes the lesser of the two.
  The probe in `status` takes no gate.

**Fail-open, visible.**
A registry that cannot be read or written within LIM-O11 lets the runtime proceed as if alone and says so at `warn`.
- **`status` only reads the registry:** it makes no directory and writes no file, and judges from the directory's metadata.
  It says `admission: ready (<taken> of <limit> slots taken)`, or `admission: not yet used (no runtime of yours has taken a slot)` when the directory does not exist yet (JSON `{state: ready, not_yet_used: true}`), or `admission: unavailable (<reason>)`;
  the first take decides for real.
- **While it lasts,** `status` shows `admission: unavailable (<reason>)`, and the task's events record `task.admission_changed{state: unadmitted, reason}`.
- **A liveness defect of the registry never stops the user's work.**
  The residual risk is THR-37's.

**The CPU part of clause C (REQ-CONF-013).**
The share is LIM-H7, `[policy.ceiling] cpu_share`, a whole percent of the machine's cores (1 to 100, default 50), never less than one core and never more than all of them.
It is one value for every task; no task raises it.
The probe reports it as `C.cpu` beside the clauses (`status`: `clause C cpu`; `--json`: `cpu: {state, primitive?, reason?}`), and nothing that decides the tier reads it.
What a person sees, and how to bound the whole runtime instead, is [The CPU share](../reference/host-tools.md#the-cpu-share).
- **Linux:** the worker's cgroup has two leaves, `worker` (the worker) and `tool` (the tools), and `cpu.max` goes on `tool` (`enforced (cgroup_cpu_max)`);
  `memory.max` and `pids.max` stay on the parent. cgroup v2 passes `cpu` to the leaves only when the cgroup above the worker's holds no process, and that cgroup is the runtime's own, which always holds the runtime: so **in practice the part is `unavailable` with its reason on Linux** (`cgroup_cpu_not_enabled (the runtime's cgroup holds processes)`, `cgroup_cpu_not_delegated`, …).
- **Windows:** a hard CPU rate on the worker's Job Object (`enforced (job_object)`), converted to the whole machine's share and read back; a rate that does not read back is `unavailable` with the two numbers.
- **macOS:** the worker's nice value lowered to 10 before its profile is applied, inherited by its tools and read back (`best effort (priority)`); never the background policy.

**The machine view (REQ-OBS-009).**
`status` has a section with:
- the user's runtimes that are executing or waiting (pid, data directory, task, since when);
- each engine gate, with the requests in flight, its width, its holders and the runtimes waiting for it;
- the slots taken against LIM-X5.

`metrics` counts `admission_wait_ms`, `admission_waits`, `line_wait_ms`, `line_waits`, `engine_wait_ms` and `engine_waits`, per task with `--task` and over all tasks without, as its other counts.
The words `running`, `waiting` and `slot` are used nowhere else with another meaning.

### 19.4 Effort levels (REQ-TASK-013, REQ-CFG-007, REQ-OBS-010, REQ-PERS-015)

What a level is for a person (which to choose, what each ships with, what a level costs and what it does not) is [Effort levels](../reference/configuration.md#effort-levels) in the configuration reference.
The reasons are those of [RFC 015](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/015-adaptive-effort.md).
This section keeps the rules.

A task is created at one of three levels, `quick`, `standard` or `deep`: fixed identifiers, ordered `quick` < `standard` < `deep`.
A level is a budget, never a permission: no level grants a tool, a path, a destination or an effect.

**The envelope.**
A level is an overlay of five keys, `[effort.<level>]`:
- `backend` (a name from `[backends]`), `steps` (LIM-T1), `deadline` (LIM-T5, a duration as `--deadline` takes it), `context_chars` (LIM-C1) and `recent_steps` (LIM-C3, 1 to 50);
- **precedence:** a flag (`--steps`, `--deadline`) wins over the level, the level over the profile, and the profile over the register's default.
  The guard counters (LIM-T2, T3, T4, T6) are the profile's alone;
- **shipped:** `standard` and `deep` have no keys; `quick` has `steps = 22` (LIM-E4) and `deadline = "10m"` (LIM-E5).
  A key in the file replaces the shipped one; a key left out is the profile's.
- **A level other than `standard` with no key, shipped or configured, is refused when chosen** (`deep` until it is configured), naming `[effort.<level>]` and what to set in it; no task is created (§20).

**`check` refuses** (each naming the level, the key and the bound):
- a level name other than the three;
- a `backend` that is not configured;
- a level that sets a key and names no backend, when there is no backend named `default`;
- a `context_chars` above its backend's;
- a `steps` above the ceiling's `max_steps`, a `deadline` outside LIM-T5's range, a `recent_steps` outside 1 to 50;
- levels whose backends are not all local or all on one remote endpoint (REQ-CFG-007), counting the levels that can be chosen: `standard`, and each level that has a key, shipped or configured; a level never changes where a task's data goes;
- an `effort_max` that is not a level, or a profile's `effort_max` above the ceiling's.

**`effort_max`** (`[policy.ceiling]` and `[policy.profiles.<name>]`; absent means `deep`).
A task's level must be at most the lower of the two:
- `--effort` above it is refused, naming the profile or the ceiling that bounds it; no task is created (§20);
- **without `--effort`** the level is `standard`, or the bound when it is lower (`chosen_by: default`, and the creation's first line says which).

**Choosing.**
`run --effort <level>` and `task new --effort <level>`.
A fork takes its source's level unless `--effort` is given, its envelope resolved from the configuration when the fork is made.
A level name that is not one of the three is a usage error (exit 2).

**Recorded and fixed.**
`task.created` and the task record carry `effort{level, chosen_by: user | default | fork, envelope{backend, steps, deadline_ms, context_chars?, recent_steps}}`, every key resolved but one: what the task runs with, not what the file said.
- **`context_chars` is recorded only when the level sets it.**
  Otherwise the task's budget is its backend's `context_chars` as it is at each step, so that lowering it for an engine whose window is too small reaches the tasks already made.
  A level's own value is bounded at each step by its backend's as it is at that step (`check` refuses a larger one; an edit after the task's creation can lower the backend's).
- The envelope never changes during the task.
  A later change of `[effort.*]` applies to new tasks; `resume --extend-steps` and `--extend-deadline` extend the task, and `task show` shows both the envelope and the extension.
- The backend is resolved by its name at every start (§20).
  The step records `backend`, `model` and `transport` (REQ-PERS-015; a step that sent no request records no `transport`), so that a task whose backend's model changed shows it.
  The notice of a changed model is said once per command, in the start's words, by the command that starts the task or by any command that follows it (from `task.model_changed`, whichever of the two meets it first), a task that recovery resumes on its own included; `task show` lists every model.
- **A task found `running` whose backend is not configured** (recovery resumed it before the file changed) is halted `backend_unavailable`, with `halt_detail` `backend_not_configured` naming the backend and the configured ones.
  **A task found `running` whose backend is configured but cannot be made** (for example a fake backend whose `script` cannot be read; a key by reference that the environment does not hold stops the whole configuration at load, §19.1) is halted the same way, with `halt_detail` `backend_unusable` and the reason.
  Neither is ever left `running`, and nothing is sent.
  The line printed gives both remedies: fix the configuration and resume, or fork the task onto another level (`task new --from-task <task> --effort <level>`).
- A task record without `effort` reads as `standard`, `chosen_by: default`, with the envelope of its own budgets.
  Every field is optional and the schema version does not change.

**Shown.**
`run` and `task new` print the level and its envelope as their first line about the task (a notice of the configuration may come before it): `effort    quick (you chose): steps 22, deadline 10m, backend default (qwen2.5-7b-instruct)`.
`task show` answers what the task cost (REQ-OBS-010), `status` lists the three levels with their backends and keys, and `not configured` for a level that would be refused, and `metrics` aggregates under `by_effort.<level>` (§17.2), with `--task` the task's own level.
The words and the JSON of each are the command line's: [`run` and `task new`](../reference/cli.md#run-and-task-new), [`task show`](../reference/cli.md#task-show), [`status`](../reference/cli.md#status) and [`metrics`](../reference/cli.md#metrics).

### 19.5 The daemon (REQ-ARCH-009, REQ-SEC-016, REQ-CLI-008, REQ-PERS-014, REQ-SCHED-008)

One daemon per operating-system user and data directory serves the control API (§4) to that user's clients.
A client that finds no daemon for its store runs embedded.
The two modes send the same requests through the same handler (REQ-ARCH-009).
What a person does with a daemon is [Running mimlys as a daemon](../running-as-a-daemon.md), and its commands are the command line's [daemon commands](../reference/cli.md#the-daemon-commands).
The reasons are those of [RFC 014](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/014-local-daemon.md).

**Where it is, and who may reach it** (REQ-SEC-016; THR-39).
- **Unix (Linux, macOS):** a Unix domain socket of mode 0600, named `d-<hash>.sock` from a short hash of the data directory's canonical path, in the registry's directory (§19.3).
  - **The socket appears at its path whole:** the daemon binds it under a name of the same length in the same directory, sets its mode to 0600, and only then renames it to `d-<hash>.sock`.
    A client never meets the daemon's socket in another mode, so a socket of another mode is never the daemon's own in the making: a client that met one would be refused, and told to remove a live daemon's socket.
    A file left under the temporary name by a daemon that was killed is removed by the next daemon under the store's lock, as the stale socket is.
    Just before the rename, the daemon looks at the socket's path, and fails, naming the step, if anything is there: a rename would replace it, where a bind would have refused.
    The instant between the look and the rename is left open.
    Only a process of the same user can act in the directory, and no other daemon of the store can.
  - **The directory is checked by both ends** whenever a socket is in it: owned by the user, mode 0700, not a symbolic link, and the socket a socket of the user's, mode 0600.
    A directory with no socket holds no daemon, and a command that only looks for one goes on.
    A path that does not fit the platform's limit for a socket (about 104 bytes on macOS) is refused, saying why, never truncated.
  - **The check is mutual.**
    The daemon reads the client's peer credentials and refuses every uid but its own.
    The client reads the daemon's and refuses to send anything to a process of another user.
- **Windows:** a named pipe, `\\.\pipe\mimlys-d-<hash>`, from a short hash of the user's SID and the data directory's canonical path, because a pipe's name is global to the machine.
  - **The daemon creates it as its first instance,** with a DACL that admits the user's SID alone, never the default DACL (which lets Everyone read).
  - **The client checks the server's process** before it sends anything (`GetNamedPipeServerProcessId`): owned by the user's SID, else refused, as a socket of another user is.
  - **The daemon reads the client's process** from the pipe (`GetNamedPipeClientProcessId`) for the session's pid and the own-tree check.
    The own tree is a process in the worker's Job Object, or in the Job Object of its own in which the daemon puts each MCP server the moment it is spawned (the server's library keeps its own job private).
    A process a server starts in the instant before that is not caught, as a descendant that leaves its session is not on Unix (THR-39).
  - **An AppContainer's token** is not the user's SID, so the pipe's DACL refuses a confined tool by construction.
  - **The Win32 calls** live in `mimlys-exec`'s module for the daemon's transport (REQ-CONF-010).
- **The daemon's own tree is refused.**
  A request from a process in a session that the daemon made (the worker's, an MCP server's) is refused, the reason said and the refusal recorded.
  On Unix this is the peer's session id (`getsid`), against the sessions of the daemon's children; on Windows, Job Object membership.
  A descendant that leaves its session (a new `setsid`) is not caught: THR-39 says so.
- **The session is verified:** the client's pid from the peer credentials, never the client's claim, and the daemon's own user as `os_user`.
  **A peer whose pid the system does not give is refused,** saying why: without it the daemon cannot tell its own tree from a client.
  Linux and macOS give one.
- **The worker leads a session of its own,** in both modes, as every MCP server does, so that the session check can tell the daemon's tree from its clients.
  A session leader is a group leader, so the kill of the worker's group is unchanged.

**The hello** (fixed for every version, never changing shape).
A connection opens with three frames, length-prefixed JSON (LIM-O22): the daemon's hello, the client's hello, and the daemon's answer (`accepted`, `refusal`, or `writes_refused`), since a refusal needs an answer.
- **The daemon's hello:** the protocol's name, the hello's version, the runtime's version, the configuration's hash, and a random salt.
- **The client's hello:** the runtime's version, the hash of its own configuration file, and, for each `env:` reference, a keyed hash of its own value under the salt.
- **What the daemon answers:**
  - **another runtime version:** refused, naming both versions and `mimlys daemon restart`;
  - **another configuration, or another value of a secret:** state-changing requests are refused, naming the remedy `mimlys daemon restart` (and the reference, never the value).
    Readers are not affected.
- **`stop` is also fixed for every version,** so that a client of any release can stop a daemon of any release.
- **A refusal's word is read by any client:** the answer carries the kind as a word and the daemon's own message.
  A client that does not know the word (a newer daemon's) shows the message and refuses as for any refusal; it never fails to read the frame (REQ-MAIN-006's rule, applied to the hello).
- **A peer that has gone is not an error of the socket.**
  On macOS, setting an option of a socket whose peer has closed answers `EINVAL`.
  Both ends read that as the peer's end, and read what it sent before it went, as on Linux.
  A user never sees `Invalid argument` for a daemon that answered and closed.
  - **Reading its credentials, too.**
    On macOS, the credentials of a peer that has closed cannot be read: the call answers `EINVAL` or `ENOTCONN`.
    Linux still gives them.
    Either way, the client sends nothing to a peer it could not check.
    **One event has one outcome on Linux and macOS:** a daemon that accepted the connection and closed it without a word (it refused the client) is "did not greet" on both, `unavailable`, saying that nothing was sent.
    A user never sees `not connected`, or a socket said to be unusable, for a daemon that refused them.

**Lifecycle** (REQ-CLI-008).
What `daemon start`, `stop`, `restart` and `status` do, as a person runs them, is [Starting, stopping, restarting](../running-as-a-daemon.md#starting-stopping-restarting); their flags and `--json` documents are the command line's [`daemon start`](../reference/cli.md#daemon-start), [`daemon stop`](../reference/cli.md#daemon-stop), [`daemon restart`](../reference/cli.md#daemon-restart) and [`daemon status`](../reference/cli.md#daemon-status).
The rules the design owns:
- **`start`** detaches (a new session, its standard streams closed) and returns once the daemon answers a hello, or fails with the reason; `--foreground` keeps it attached, for a service manager or a test.
- **`stop`** pauses running tasks at their next boundary (REQ-CLI-005's rule, within LIM-O2 for an execution) and resumes none.
  While it waits for an action that cannot be undone (up to its own deadline, within LIM-O24), the client says which action it waits for and until when.
  It lists every task it paused, every task that waited in line, and every stalled task it could not pause, with its failure and that the next start recovers it, then exits.
  - **It says the daemon stopped only when the store's lock is free:** a daemon that took the store meanwhile (one started on demand that was waiting for the lock) is stopped too, and named.
    If the store is still held when its wait for the lock ends, the command fails, naming who holds it, and never reports `running: false`.
  - **The wait has one bound:** LIM-O23 from the first daemon's answer, not counted again for each daemon it stops.
    A `daemon stop` ends, whatever starts meanwhile.
  - **A `daemon stop` that finds no daemon answering, while a daemon holds the store** (one that is starting, or has not placed its socket), fails the same way, naming it.
    A store held by an embedded command is no daemon: `stop` says that no daemon runs, and names the command's pid.
  - **`toolchain revoke --all`** stops the daemon with the same wait.
- **`restart`** is a stop, a start, and the resumption of exactly the tasks the stop paused, with the tasks that waited in line put back in it, in their order.
  The line itself lives in the daemon, not in the store: a daemon that ended any other way leaves its queued tasks `created`, and `status` lists them.
  A task the stop found stalled is not resumed by the restart; it is said with what the new daemon's start made of it, read after the start through the daemon as `task show` reads it, never assumed.
- **Idle:** no client connected, and no task running, queued or waiting for the user.
  A daemon idle for LIM-O13 exits and says so in its log.
  `[runtime] daemon_idle` sets it, `never` included.
- **A dead daemon:** a client whose connect is refused, or not answered within LIM-O14, with the store's lock free, says `daemon not running` once, and runs embedded.
  **It removes the stale socket only while it holds the store's lock** (an embedded command that writes takes it), so a daemon that starts meanwhile cannot lose its socket to it.
  A command that does not take the lock leaves the socket, for the next daemon or writing command to remove: a probe of the lock, then a removal, would leave an instant in which a starting daemon's socket could be removed.
- **On-demand start** (`[runtime] serve = "on_demand"`, opt-in; the default `manual` is the behaviour above).
  - **The first client that finds no daemon starts one,** detached (Unix: a new session; Windows: a new process group with a console that has no window, which its children share, so that a tool server opens no window and the terminal's Ctrl-C and closing do not reach it), waits for its hello within LIM-O23, then sends its request through it.
    The daemon outlives that client.
  - **Two clients that start one at once:** the store's lock decides.
    The second daemon names the first and exits, and its client connects to the first.
    **A daemon that finds the store held by a daemon exits at once:** it does not wait for the lock, so no daemon is left waiting to take the store after the first one ends.
    A store held by anything else is waited for, LIM-O3, as an embedded command waits.
    A lock taken for an instant by a command that reads is retried briefly, not taken for a daemon's.
  - **A holder that cannot be told is not taken for something else.**
    Some readings say nothing of the holder: a lock file that exists and cannot be opened, a lock that cannot be tested, or a registry or a holder's record that cannot be read in time.
    Only a lock file that is absent says that the store is free.
    Every reader of the holder waits on such a reading as it waits for a daemon, within its own bound, and never goes on from it as from a free store or from a holder that is no daemon:
    - **A start whose daemon lost the store** keeps waiting on such a reading, within LIM-O23, as for a daemon that does not answer yet.
      Past LIM-O23 it fails, saying what could not be told.
    - **A command that meets a daemon as it ends** (below) waits on such a reading as for that daemon, within LIM-O23.
      Past it, it says what it found, as it does for a daemon.
    - **A `daemon stop`** waits on such a reading within its bound, as for a daemon that holds the store without answering.
      Past the bound it fails, saying what could not be told.
      It never says that no daemon runs.
    - **Only a holder that was read and is no daemon** is acted on at once, after the brief confirmation above.
  - **A holder's record goes in the instant its lock does.**
    A holder that ends closes its database, then removes its record, then unlocks, whether it releases the store or is dropped without releasing it.
    The window in which the store is held and its holder has no record is then as short as the platform makes it.
  - **A daemon met while it ends** (its idle exit, or a `stop`).
    A command that meets a daemon as it ends, **before it has sent its request**, runs as it would have with no daemon: embedded under `manual`, or it starts one under `on_demand`.
    A daemon that refused the client is still "did not greet", as above.
    The client knows the daemon is ending by its refusal `stopping`, or by its socket gone or replaced: the daemon removes its socket before it closes its listener.
  - **What a command says when the daemon goes away under it.**
    A command never leaves the user unsure whether it acted:
    - **nothing was sent,** and no daemon can be had (under `on_demand`, a `daemon stop` in progress ends each daemon started): it fails `unavailable`, reason `not_sent`, saying that nothing was done and that it can be run again.
      A request counts as not sent only when no byte of it can have left: no usable daemon was there to write to, or the write accepted no byte and failed as a broken or unconnected pipe.
      In doubt, it was sent.
      A command not sent is run again once, as with no daemon, and only while nothing it sent could have changed anything; a command that had already made a change fails `not_sent`, saying that what it did stands;
    - **the request was sent, and its answer was lost:** it fails `unavailable`, reason `answer_lost`, saying that the request may have taken effect and which command shows whether it did (`mimlys task list`, `mimlys task show <task>`).
      It is never run again by itself, in another mode or by another daemon.
  - **A daemon that ends answers what it took.**
    Before it releases the store, it waits for the requests it is handling, at most LIM-O1.
    Past that, it releases nothing itself, and keeps its record; the process's end releases both.
    It releases the store first and drops its registry record last, so that no moment shows the store held by no daemon.
  - **What reports, never waits.**
    `status` and `daemon status` look once (LIM-O14) and say what they see, at once: a daemon that holds the store and does not answer is named, as starting or ending, with its pid.
    In `--json`, `daemon status` says `running: true` with `answers: false` and `state: "starting_or_ending"` for it; `answers` is absent when the daemon answers.
  - **Known limit:** on Windows, a first look that meets a daemon's pipe in the instant it closes is not told from a refusal.
    It is not measured.
    It fails as "did not greet", and running the command again succeeds.
  - **A daemon started on demand** inherits that client's environment, so its secrets are that client's (the hello compares them, above), and the client says once that it started one, with its pid.
  - **A start that fails** says why, and the command does not run embedded instead: a user who asked for a daemon is not given another mode silently.

**One owner, one scheduler** (REQ-PERS-014, REQ-SCHED-008).
- **The daemon holds the store's lock for its life.**
  An embedded runtime that meets it names the daemon's pid.
  **What a command does with its own runtime goes through the daemon** while one serves: `mimlys model probe` and `mimlys toolchain grant` and `revoke` are requests the daemon runs, never refused for the lock.
  **`toolchain grant` and `revoke`** are checked by the client (the path it resolved, the user's confirmation) and again by the daemon, which writes the permission as the user and its record over its own handle, and then reads again which declared host tools a task may be offered, so that **the next task's tool sees the grant**;
  a request sent once more after a broken connection is answered with the first answer (the daemon keeps the last sixteen by the request's id).
  They start no daemon under `serve = "on_demand"`.
  **`revoke --all` stops the daemon first, as `daemon stop` does**, and the daemon ends after the answer, because it runs its tasks under the permissions, the profile and the record that the request removes;
  the plan says so before the question, and `--json` adds `daemon: {stopped, pid, paused, queued}`.
- **Two creations or resumptions at once** through one daemon are taken one at a time, each for its request alone, so that LIM-X1 and the snapshots see one at a time.
- **The daemon's record in the registry** is a file of its own kind (`daemon-<id>.daemon`, with its lock held), not an entry, so that a release that reaps an entry it cannot parse leaves it alone.
- **The daemon's driver owns every client's tasks:** LIM-X1 and LIM-X2 are counted across them, and the engine gate is the daemon's. Its clients take no registry slots, and the daemon is recorded in the registry, so that the machine view of `status` shows it.
- **A stalled task holds no place.**
  LIM-X1 counts the tasks a step runs, and a stalled task (driver section) is not one.
  When a task stalls, the next task in line starts, as when a task leaves `running`; a task started later does not wait behind it.
  `daemon status` names it as stalled, apart from the task that runs: otherwise a stalled task would hold the one place, and every later task would wait behind a task no step runs, until the daemon's next start.
- **A daemon drives every task its start's recovery set running** (`recovery.auto_resume`, §16.3).
  In the order the recovery found them, each takes the place or waits in line, as a resumed task does, and its step runs.
  A task the recovery set running is never left `running` with no step and no stall: nothing would step such a task, and it would hold the place for the daemon's life.
- **A task that waits in line with no step in flight is at its boundary.**
  A task the start's recovery set running, or a decision set running behind the task that holds the place, waits in line `running` in the store.
  A pause, the user's or a stop's, pauses it at once and takes it out of the line.
  `daemon stop` lists it as paused, and `daemon restart` resumes it.
  A stop never leaves a task that waited unnamed.
- **A decision waits for the place, as a resume does** (REQ-SCHED-001).
  `approve`, `reject` and `answer`, and a `grant` or `revoke` that sets a task running, are recorded at once.
  If another task holds the place, the task waits in line behind it, `queued behind task <id>`, and its step runs in its turn.
  `daemon status` never shows more running tasks than LIM-X1 allows.
- **What the start found `running` and did not recover holds no place:** a task whose record holds a word of a newer release, which the recovery leaves as it is (REQ-MAIN-006).
  The probe's own runtime counts what LIM-X1 counts, so `model probe` through a daemon is not refused for a stalled task.
- **`recovery.auto_resume` is a daemon's.**
  An embedded command has no process to drive a recovered task, so its recovery halts the task `recovered` (resume to continue), whatever `auto_resume` says.
  Otherwise the task would be left `running` with no step, recovered again by every command that writes, and every new task would be refused `conflict` without naming it.
  The `conflict` of LIM-X1 names the task that holds the place.
- **A task that waits in line says so:** `queued behind task <id>, running since <time>`.
  **The wait is recorded** (`task.line_changed`, §17.1), and `metrics` counts it (`line_wait_ms`, `line_waits`), as an admission's wait is, so that the events explain a task that started late.
  The line's length and the clients connected are what `daemon status` shows; they are not metrics.

**Following and requests over the socket.**
- **Readers stay direct** (REQ-PERS-013): a follower reads the task and its events from the store.
  The daemon tells it of a change (a frame), with LIM-O15's poll as a safety.
- **The commands that follow a task** (`run`, `approve`, `answer`, `task resume`) follow in both modes unless `--detach` is given.
  `--detach` needs a daemon, and in embedded mode it is refused, saying so.
  - **Ctrl-C** in a following client sends the stop requests of §4, as in embedded mode.
  - **A client that goes away** leaves the task running, and the daemon goes on.
- **A broken connection:** the client reconnects within LIM-O14 and sends the same request once more, with the same id (§4), and answers with what the store recorded.
  When no daemon answers the repeat, the client says what it is certain of: `not_sent` or `answer_lost`, as "What a command says when the daemon goes away under it" above says (§4).

**The daemon's log** is a file under the data directory (`logs/daemon.log`).
The file is bounded by LIM-O20 and its rotated copies by LIM-O21, the oldest dropped.
It holds the connections, which are not events.
A refusal of a peer of the daemon's own tree, or of one whose process id the system does not give, is both a line of the log and the event `daemon.refused` (§17.1), because a refusal is what an audit looks for.
A peer of another user is refused before anything is read, and is named in the log only.

**`status` in both modes** says which mode is in force, and, when served, what `mimlys daemon status` says first.

### 19.6 The first hour: `mimlys demo` and `mimlys init` (REQ-CLI-010 to REQ-CLI-012)

The walk through the first hour is [Getting started](../getting-started.md): [the demo](../getting-started.md#4-the-demo), [your model](../getting-started.md#5-your-model) and [a first task](../getting-started.md#6-a-first-task).
Each command's options, output, `--json` document and refusals are the command line's: [`demo`](../reference/cli.md#demo) and [`init`](../reference/cli.md#init).
The headline of `status` (REQ-CLI-010) is in §19.2.
What stays here is what the two commands must hold.
The reasons are those of [RFC 018](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/018-the-first-hour.md).

**`mimlys demo [--yes] [--keep]`** shows a task end to end without a model, and proves that this installation works: the same binary, worker, store, workspace and approval card as any task.

- **Where it works.**
  In a directory of its own, `<data_dir>/demo/<id>/`, made private as the data directory is.
  It holds:
  - `project/`, a sample project of one file, `greeting.txt`, reading `Hello, wrold!`;
  - `script.json`, the decisions of the fake backend;
  - `config.toml`, a configuration whose `data_dir` is `data/` beside it, whose `default` backend is that fake one, and whose profile asks before `write_file` and says `on_reject = "halt"`;
  - `data/`, the demo's own store.

  `<data_dir>` is the one the person's configuration names when it loads, and otherwise the platform's. The demo reads nothing else of the person's configuration, and never opens the person's store: `task list` does not show its task.
  It is always embedded, whether a daemon runs or not.
- **What it shows, in order.**
  Each step is said first in one plain sentence, then shown as mimlys prints it.
  Before the first event line, one sentence says what those lines are: mimlys's own record of the task, as `mimlys run` prints it.
  1. the copy of the sample project into a private workspace;
  2. the plan (read the file, fix the spelling);
  3. the read;
  4. **the real approval card** for `write_file`;
  5. completion;
  6. the diff, as `mimlys promote --patch` prints it;
  7. **the real confirmation of `promote`,** into the demo's own `project/`;
  8. the file as it reads after the fix.

  Then one sentence says what this means for the person's own project: nothing reaches it until they run `mimlys promote`.
- **Rejecting or halting at the card is a valid path.**
  The demo says what happened (nothing was written), and ends.
  A stop signal pauses the task as for any task, and the demo then ends, removing its directory unless `--keep`.
- **The end.**
  The demo removes its directory and says so, naming it.
  With `--keep` it keeps the directory, marks it kept (a file `kept` in it), and prints the commands that look at it and that the person removes it.
  A demo directory left by a process that was killed is removed by the next demo, which says so.
  A kept one is never removed by mimlys.
  `status --storage` lists both, each with its path and size: `demos_left` and `demos_kept`, each left out of `--json` when empty.
- **Without a terminal, or with `--json`, and without `--yes`,** the demo is refused before anything is made (`invalid_request`).
  With `--yes` it approves the write and the promotion, and each approval says `(approved by --yes)`.

**`mimlys init [--engine llama-server|ollama|other] [--url URL] [--model NAME] [--yes]`** writes a first configuration for a model on this machine.

- **The path.**
  - **Where it writes:** the path `check` reads (`--config FILE`, else `MIMLYS_CONFIG`, else the platform's).
  - **A file that exists there is never changed:** `invalid_request`, naming it, with `mimlys check` as the next step.
  - **How the file is made:** created whole (written beside it, then moved into place, refused if one appeared meanwhile).
    The folder, when init makes it, is private as the data directory is.
    On Unix the file is mode 0600.
- **The questions, with a terminal and without flags:**
  1. **Which engine.** llama-server (llama.cpp), Ollama, another OpenAI-compatible server on this machine, or none yet.
  2. **Whether to look for it.**
     At `http://127.0.0.1:8080/v1` for llama-server and `http://127.0.0.1:11434/v1` for Ollama; for another server, the person types its address.
     Looking is one listing of models within LIM-M4, at that address only, and the engine's own read-only reports of its context where it has them (llama-server's `GET /props`; Ollama's `GET /api/ps` and `POST /api/show`, a read despite its method).
     **Looking sends no completion request:** one loads the model in Ollama, and the person agreed to a look.
     A completion is sent only by the probe, after question 5.
  3. **Which model,** from those the engine lists.
     One alone is confirmed; none, or an engine that does not answer, lets the person type the name, and says the engine was not reached.
  4. **Whether to install the JavaScript interpreter now.**
     The question names the address it downloads from, and says that the file is checked against the hash this release pins.
  5. **Whether to check that the model acts:** the fitness probe of `model probe` (REQ-MDL-011), at most LIM-E2 steps and LIM-E3.
     The question says so.
- **The answer.**
  - The file is written, and init says where.
  - **The probe's class** is said as `model probe` says it: acts or not, never "will finish".
  - **The engine's context,** when the engine reports it (from the look, or after the probe for an engine that says it only once the model is loaded) and it is below what a task needs: the gap is named, with how to raise it (`-c` for llama-server, `num_ctx` in an Ollama Modelfile; [Your model](../model.md#the-context-an-engine-needs)).
    Unknown without the probe, it is not guessed: `mimlys status` reads it later.
  - **A store in use** (another runtime of the person's holds the store the written file names): the interpreter and the probe are skipped, and init says so.
    The file is written.
  - **The next step:** `mimlys run "<goal>" --scope <your project>`.
  - **"None yet"** writes the commented template with `[backends.default]` commented out, and says what to fill in and where to read how ([Your model](../model.md#a-local-model)).
- **On this machine only.**
  An address whose host is not a loopback address is refused, naming [Where a backend is](../reference/configuration.md#where-a-backend-is-locality).
  init never writes `locality = "remote"` and never sets a policy, never downloads a model, and never edits a file.
- **The file** is commented for a person:
  - `config_version = 2`;
  - `[backends.default]` with `kind`, `url` and `model`, each with a line saying what it is;
  - `[runtime]`'s `serve` and `admission_slots` as commented examples;
  - the book's address, `https://nabbisen.github.io/mimlys/` (the published book, §22.2).
- **Without a terminal:**
  - **with `--engine`:** the flags answer the questions, and `--yes` answers yes to the rest (looking, the interpreter's download, the probe);
  - **with `--engine` and `--model`, no `--yes`:** no look, no download and no probe;
  - **with `--engine` and neither `--model` nor `--yes`:** refused, saying to name the model or add `--yes`;
  - **with `--url` and no `--engine`:** the engine is `other`;
  - **an engine listing several models with no `--model`:** refused, naming them;
  - **with no flags:** the commented template is written, as "none yet".

**What names them.**
- **`status`'s headline:** `next` for `no_backend` is `mimlys init` when no configuration file exists, and the configuration's path otherwise.
  `init` never edits a file, so a file that exists is the person's to edit.
- **The first run** (a command that needs a backend and finds no configuration) names `mimlys init` and `mimlys demo`.
- **`--help`** ends with "Start here": `mimlys demo` (see it work, no model needed), `mimlys init` (set up your model), `mimlys run "<goal>" --scope <dir>`.
  The main commands (`run`, `approve`, `promote`, `status`, `init`, `demo`) show an example each.
## 20. Failure and degradation

| Condition | Visible behaviour | Requirement |
|---|---|---|
| A model backend that does not answer during a step of a task already made | retries per LIM-M3, then halt `backend_unavailable` | REQ-MDL-003 |
| A model backend answers with a redirect | not followed; the request fails naming the host the redirect points to, as an unreachable backend does; nothing is sent there | REQ-SEC-010 |
| A level chosen that has no key, shipped or configured (`deep` until it is configured) | `run --effort <level>` and `task new --effort <level>` refused, naming `[effort.<level>]` and what to set in it (a backend, or a budget); no task is created | REQ-TASK-013 |
| A level above the profile's or the ceiling's `effort_max` | `run --effort <level>` and `task new --effort <level>` refused, naming the bound and where it is set; no task is created | REQ-TASK-013 |
| A task's backend that does not answer at a creation that starts it (`run`, and `task new` without `--hold`, at every level and with or without `--effort`) | refused with the backend's name and the reason (`unavailable`, `component: "model_backend"`); no task is created. The line names `[backends.<name>]` to fix, and names `[effort.<level>]` only when that level is what chose the backend. `task new --hold` contacts no backend | REQ-MDL-010 |
| A daemon's socket refused, or not answered within LIM-O14, with the store's lock free | `daemon not running` said once, the command runs embedded; the stale socket removed only under the store's lock | REQ-CLI-008 |
| A client and a daemon of different runtime versions | refused at the hello, naming both versions and `mimlys daemon restart` | REQ-SEC-016 |
| A client whose configuration or a secret's value differs from the daemon's | state-changing requests refused, naming `mimlys daemon restart` (and the reference, never the value); readers unaffected | REQ-SEC-016 |
| A request from a process of the daemon's own tree | refused, with the reason, and the refusal recorded | REQ-SEC-016, INV-13 |
| A peer whose process id the system did not give (neither Linux nor macOS ever does) | refused, saying that the system gave no process id and the daemon cannot tell its own tree from it; the refusal recorded (`daemon.refused`, `no_peer_pid`) | REQ-SEC-016 |
| A peer of another user, or a socket directory that is not the user's own, mode 0700 | refused before anything is sent or read | REQ-SEC-016 |
| A task's backend that is not configured, at a start | the start refused, naming the backend and the configured ones; the task stays as it was; nothing moves it to another backend | REQ-MDL-010 |
| A task's backend that is `remote` under a profile without `external`, at a start | the task halts `policy`, naming the backend and the profile, before any request is sent | REQ-SEC-010 |
| A task's backend serves another model under the same name, at a start | the task goes on; a notice at the start names both models; each step records its model, and `task show` says the task used more than one. The first step decided by the new model writes `task.model_changed`, and every command that drives or follows the task, served or embedded, says the notice from it, in the start's words, once, whichever came first (`events` shows it as the event it is) | REQ-MDL-010, REQ-PERS-015 |
| Model output unparsable | rejection `malformed`, feedback; LIM-T2 rejections halt | REQ-DEC-003 |
| Out-of-scope path | `denied`, no filesystem access, no existence leak | REQ-DEC-007 |
| Infinite loop in generated code | `fuel_exhausted` or `deadline`; feedback | REQ-SBX-002 |
| Allocation bomb | `memory_limit`; feedback | REQ-SBX-002 |
| Output flood | `output_limit`; excerpt plus blob; feedback | REQ-SBX-005 |
| Failed write action | rolled back; observation says so | REQ-TOOL-010 |
| Worker dies | `host_fault{worker_died}`; worker restarted up to LIM-X3 | REQ-ARCH-008 |
| Confinement clause unavailable | host tools unavailable; tier `core`; reason shown | REQ-CONF-004 |
| Mandatory clause best-effort | tier `core`, unless `policy.accept_best_effort` names it: then `full (… accepted …)` shown in `status` and in approvals | REQ-CONF-004 |
| Host tool argument outside the declaration | rejection `denied{argument_not_allowed}` naming the position and the value, or the bound | REQ-CONF-006 |
| Runtime crash | recovery of §16.3; nothing replayed; a panic of mimlys itself: §20.1 | REQ-PERS-007 |
| An approval or a question reaches its expiry (this release gives none an expiry: LIM-A1) | halt `approval_expired` or `question_expired` | REQ-APR-006 |
| Workspace quota | halt `workspace_quota` | REQ-WS-008 |
| Part of the workspace cannot be read (an action changed its permissions, or another failure of a read) | halt `workspace_unreadable`, the event `workspace.unreadable{path, kind?}`, a line naming the path and the remedy (restore its permissions, then resume, for a permission problem; the failure's own words otherwise); after a rollback that failed, the line also says that the workspace was not rolled back (`rollback_failed` on the halt's state change); never an internal error that leaves the task `running` | REQ-WS-004 |
| Second runtime on the data directory | refuses to start, `conflict`, naming the holder (`the store is in use by runtime <pid> since <time>`) | REQ-PERS-001 |
| Engine context smaller than one request needs (the budget's tokens at the transport's lowest measured characters per token, plus `max_tokens`) | `status` shows `context: <n> tokens per request (needs about <m>)` and a warning with the engine's remedy (llama.cpp's `-c` for all its slots, or Ollama's `num_ctx`); `run` and the commands that drive steps say it once on standard error; the run goes on. The context is the engine's word (llama.cpp's `/props`; Ollama's `/api/ps` for a loaded model, else the Modelfile's `num_ctx`), else `unknown`, never assumed | REQ-MDL-003 |
| MCP definition changed | tool unavailable for the task; `tool.unpinned` | REQ-MCP-002 |

### 20.1 A panic

A panic is a defect of mimlys, never a user's error.
[RFC 020](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/020-current-dependencies-and-the-panic-rule.md) gives the reasons for the rule.
**What a panic may have left half-changed is never used again.**
The store is the truth: each transition is one transaction, and the recovery of §16.3 handles a process that ended at any point.

| Where the panic happens | What follows |
|---|---|
| A model backend or a tool provider (an adapter) | contained: `unavailable`, with `component` `model_backend` or `tool_provider` (§18); the task goes on as for any unavailable component |
| One execution inside the worker | contained: the execution's outcome is `host_fault`; the worker goes on |
| One request inside a daemon | contained: that request's connection closes, and its client gets an error, never a hang; the daemon goes on serving other clients and tasks |
| While a lock is held whose data cannot be left half-changed (one assignment, a counter, a cache that is rebuilt, one insert or remove; the field's comment says which) | the lock is recovered and used; nothing else follows |
| While a lock is held whose data moves in several steps | the process ends at the lock's next use, even inside a containment (as in the last row) |
| Inside a write to the store | the write's transaction is rolled back as the panic unwinds; the connection is recovered. A recovered connection with a transaction still open ends the process (as in the last row) |
| Anywhere else: the `main` thread, the embedded runtime, a daemon's long-lived task (the idle watch, the watcher of changes, the signal listener), a reader thread | the process ends at once. On stderr (and in a daemon's log), the panic's line, then one line saying that mimlys ended after a defect and what to do. A daemon removes its socket first. Exit code 101 (the one exception is below). A daemon's clients get `unavailable` with `component: "daemon"` (the answer was lost), never a hang. The next command, or `daemon start`, recovers the tasks it was running: each is `halted` with `recovered` (§16.3) |

- **Release builds unwind** (no `panic = "abort"`): a containment needs it.
- **Exit code 101 is not one of the covered codes** (0, 1, 2; §19.2).
  A defect of mimlys's own ends with it, and the contract's page lists the codes that are covered.
- **One exception: an ending that is held up is aborted.**
  The ending writes its lines on threads of its own, each waited for at most 1.5 seconds, so that a lock another thread holds delays one step and no other.
  A watchdog thread, started first, aborts the process if the ending has not finished after five seconds.
  The process then ends by `SIGABRT` on Linux and macOS, and by the system's own abort where it has no such signal, and not by the code 101.
  This is the only case in which the code differs.

---

## 21. Security

### 21.1 Order of evaluation

The order of §6.3, preceded by the session check of the control API and followed by result normalization and audit persistence.
No later stage compensates for a skipped earlier stage.

Any error in validation, policy, confinement, sandbox setup or persistence results in no execution (REQ-SEC-003).

### 21.2 Invariants (REQ-SEC-004)

| # | Invariant |
|---|---|
| INV-01 | No executor call without an authorized action constructed by the validator |
| INV-02 | Model text never changes grants, budgets, policy, approvals or tool visibility |
| INV-03 | An out-of-scope path is `denied` before any filesystem access, identically whether it exists or not |
| INV-04 | Every execution has a deadline and output limits; sandbox executions have fuel and memory limits too |
| INV-05 | Every transition is durable before its consequences are visible |
| INV-06 | An approval binds to one action hash and one grant-set hash and is consumed once |
| INV-07 | No non-reversible effect is re-executed while its outcome is unknown |
| INV-08 | Snapshot and restore never follow symbolic links; the database references only materialized snapshots |
| INV-09 | Nothing enters the model context without a provenance label; the capability summary (the grants), halts, rejections and unresolved failures are never pruned |
| INV-10 | Nothing writes to the project scope except promotion and the rollback of a promotion, which puts back what that promotion replaced |
| INV-11 | Grants never exceed the ceiling and never widen |
| INV-12 | A restart never turns an unfinished action into a success |
| INV-13 | The sandbox and the worker have no network; external network exists only through tools with a matching `network` grant, or through a declared dependency step (`network = true`) under its own `host_tool` grant, whose destinations the runtime cannot bound and whose declaration and status say so (REQ-CONF-007, THR-35) |
| INV-14 | Secrets never appear in prompts, observations or logs, nor in the environment of the worker or of a tool; an MCP server receives in its environment only the secrets its own `env_secrets` declares |

### 21.3 Consistency rules (REQ-PERS-006)

| # | Rule |
|---|---|
| CONS-01 | A `completed` task has no step, action, approval or question that is not terminal |
| CONS-02 | No action is `running` under a task in a terminal state |
| CONS-03 | Every `succeeded` action that required approval has a `consumed` approval; every execution belongs to an action that was authorized (a `proposed`, `waiting_approval` or `rejected` action has none) |
| CONS-04 | Every snapshot row has its manifest, with the recorded hash; every object's reference count is the number of manifests that name it; every promotion's backup is a recorded snapshot; every rollback names a recorded snapshot (unless its task's workspace was deleted, which removes the snapshots and leaves the events) |
| CONS-05 | Every approval's action hash is the hash of the action it names |
| CONS-06 | Every open approval (`pending` or `approved`) was made under the task's present grant set: its grant-set hash is that set's hash |
| CONS-07 | Every action's status and every task's state is a word of its vocabulary (a word that a newer release wrote is not a violation, REQ-MAIN-006) |
| CONS-08 | The step counter is within its budget, unless the task is `halted` or in a terminal state. A consecutive counter (rejections, failures, identical decisions) is held within its budget where it is written: a step never raises one above it, though a task resumed after the halt reaches the same budget again, and a resume holds one that an earlier release left above it. A store that holds one above its budget, as release 0.17.1 may write one, is not refused (RFC 022 decision 20) |

---

## 22. Versioning (REQ-MAIN-001, REQ-MAIN-002)

Independently versioned (the whole list, with where each is defined and whether the contract covers it, is [the contract's page](./contract.md)):
- the decision schema (`DECISION_SCHEMA_VERSION`, 1);
- the action, execution and observation schemas (`ACTION_SCHEMA_VERSION`, 2);
- the event schema (`EVENT_SCHEMA_VERSION`, 2);
- the configuration schema (`config_version`, 2; a file that says 1 is refused, naming the two edits that convert a file, REQ-CFG-007);
- the persistence schema (`SCHEMA_VERSION`, 4) and the version of each record it holds (`RECORD_VERSION`, 1);
- the worker protocol (`PROTOCOL_VERSION`, 2);
- the daemon's hello (`HELLO_VERSION`, 1) and its frames (`FRAME_VERSION`, 1);
- the registry's entries (`ENTRY_VERSION`, 1) and a daemon's entry (`DAEMON_ENTRY_VERSION`, 1);
- the fitness probe's record, `probe-results.json` (`probe_results::VERSION`, 1).

**The contract's page** has one row for each part of the contract: what it is, where it is defined (a section of this document, a reference page), its version where it has one, and whether semantic versioning covers it.
A part that only two processes of one release ever exchange (the worker protocol; the daemon's frames after the hello, since a client and a daemon of another version refuse each other at the hello, §19.5) is listed, with its version, as **not covered**, so that a reader knows why it may change.
A test reads the page and fails when a version constant of the code is missing from it, or is given another value.

**The environment is part of the contract where a release reads or sets it.**
A variable that a release build reads (`MIMLYS_CONFIG`, a secret named by `env:NAME`, `XDG_RUNTIME_DIR`, …) or sets for a process it starts is named in the book; it is covered only where the contract's page marks it covered, as every other part is (§22.6): `MIMLYS_WORKER`, the marker of the worker, is not covered, like the worker protocol.
A variable that only a debug build, a test or a binary no release ships reads is a test seam, and is not covered (`MIMLYS_RUN_DIR`, `MIMLYS_PRETEND_VERSION` and `MIMLYS_WORKER_BIN`: a release runs the worker that stands beside its own executable, which is why the worker protocol is not covered).

Every task records the decision, event and action schema versions, the policy hash, the tool-definition hashes and the runtime version in force at creation (`task.versions`).
A task record that lacks the event and action versions reads with the values of the release that wrote it, taken from its `runtime_version`: the event schema is 1 for a task written by a release up to 0.8.0 and 2 for one written by 0.9.0 and after, and the action schema is 1 for a release up to 0.7.1 and 2 for 0.8.0 and after (a `runtime_version` that is not a release reads as the current version).

**A store from a newer release is refused, and it is not a defect of mimlys (REQ-PERS-002, REQ-CLI-010).**
A store whose persistence schema is newer than the release's is refused by every command, without a change to it, with the kind `unavailable`: the message names both versions and says that a newer release wrote the store and that it reads with that release or a later one.
The store records its schema version, not the release that wrote it, so the message names no release.

**When a version changes.**
An additive field, or a value a reader may ignore, raises nothing.
A renamed or removed field, event or code, or a changed meaning, raises the version by one and is announced in the changelog (REQ-MAIN-001).
Every name, field, state, effect, code and command in this document is part of the external contract, except a part that the contract's page marks not covered and the Rust names of §3 (§22.6).

**A reader meets a newer release's word (REQ-MAIN-006).**
An event, a task state, a wait kind or a reason that a command reading the store does not know was written by a newer release.
The command shows it by its name and its raw fields, marked `unknown to this release`, and goes on: a listing never fails for it, and neither does `task show` of the task that holds it.
A writer (a command that runs steps) refuses to act on such a task, naming the word and saying which release wrote it is needed.
Input from outside the store (the configuration, the model's reply, a tool's result) keeps refusing an unknown value, as every fixed vocabulary does.
**The shape.**
- **Text:** the word as written, then `(unknown to this release)`.
- **JSON:** the record as written, and the object that holds the word gains `unknown_to_this_release: [{field, word}]`.
  - `field` runs from that object's root: `.` between names and `[i]` for a list (`wait_kind`, `pending.pending`, `notices[0].code`).
    A map or a list of words is named by the field that holds it (`events_by_name`).
  - A record that holds no such word never carries the key, so a store of an earlier release reads byte for byte as before.
- **Where the key sits:** `events` puts it on the record, `task list` on the row, and `task show` on the task.
  `task show` also gives `unknown_records: [{kind, key, record}]` for the task's other records that hold one.
- **A writer refuses with the error kind `state`,** naming the record, the field and the word.
  This covers every command that changes or runs a task, `task delete` included, and `prune` leaves such a task and lists it.
  A task is refused when any of its records holds such a word, events included, because a writer never acts on a task it cannot read whole.
- **Recovery at a start** leaves such a task as it is and says so once per start on standard error.
- **Free text is not marked.**
  A field that the schema gives as text is shown as written.
- **A field that carries a word of a vocabulary is that vocabulary.**
  `task.state_changed`'s `from` and `to` are task states, and every other event field that holds a fixed word (§17.1) is documented with its words.
  Each is written from one typed list, so that no other word can be written, and is read as every vocabulary is: a word a newer release wrote is shown marked, as above.
  The words are the strings written, byte for byte.
  **A word an earlier release wrote stays known:** a store of 0.9.0 or later reads with no mark.

### 22.1 The release archives (REQ-ENG-007)

The release workflow, its tag check, its builds, its smoke test, its publication and its permissions are in [The release](./releasing.md#the-release).

Releases are built and tested on Linux (x86_64, aarch64), Windows (x86_64) and macOS (aarch64); macOS x86_64 is built and tested under Rosetta 2 on the arm64 runner, and the confinement behaviour of Intel hardware is not tested (REQ-PLAT-002).

### 22.2 The published book (REQ-ENG-008)

The book's workflow, its checks and its deploy are in [The book](./releasing.md#the-book).

### 22.3 Tested blocks (REQ-ENG-009)

The pages, the marks, the languages, the check, the guard of every command and the runner are in [The tested blocks](./releasing.md#the-tested-blocks).

### 22.4 Contributions and reports (REQ-ENG-010)

The contribution terms, the sign-off check and the issue forms are in [The sign-off](./releasing.md#the-sign-off).

### 22.5 The model jobs

The model jobs, their pins and their downloads are in [The model jobs](./releasing.md#the-model-jobs).

### 22.6 The compatibility policy (REQ-MAIN-001)

**What is covered.**
The parts that the contract's page (`docs/src/maintainers/contract.md`) marks covered, and nothing else.

**What a change is.**
The kinds below are named for what they are, each with the release it comes in.
- **A change to a covered part that is not an addition** comes only in a minor release, and is announced in the changelog under "Changed":
  - a command, flag, field, key, event, state, code or value removed or renamed, or its meaning changed;
  - a version of a covered part raised (§22);
  - a configuration or store version that is no longer read.
- **An addition** comes in a minor release, and is announced under "Added":
  - a new command, flag, `--json` field, error kind, `detail` key, event, or value that readers may ignore (REQ-MAIN-006);
  - a new covered part;
  - a raise of the minimum Rust version (`rust-version`);
  - a Rust tier covered (its items no longer hidden).
- **A fix** comes in a patch: it makes the program do what its pages say, and changes no covered part otherwise.

**Not covered:**
- a message's wording (its kind and the keys of its `detail` are covered);
- a limit's default, within the limit's range (`limits-and-defaults.md`);
- a part the page marks not covered, with its reason (the worker protocol; the daemon's frames after the hello), and the test seams (§22);
- **every Rust item of the six crates,** and their Cargo features, each of which is for tests and is never in a release.

**A configuration or store version stays readable** for at least one minor release after the release that brings its successor.
A release that no longer reads it is announced in the changelog, and comes only in a minor release.

**The crates.**
- `mimlys`, `mimlys-core`, `mimlys-exec`, `mimlys-mcp`, `mimlys-model` and `mimlys-persist` carry the program's version, and depend on each other at exactly that version (`=`).
  Cargo therefore never pairs a crate with a sibling it was not tested with, `cargo install` without `--locked` included.
- Their version says which program they belong to.
  It says nothing about the compatibility of their Rust items.
- **Every public item is `#[doc(hidden)]`.**
  Each crate's top-level documentation and its crates.io description say that it is part of the mimlys program and not a library, and that its items may change in any release.
- **A check in the `rules` job keeps this whole.**
  It refuses an item at a crate's root that is public and not hidden, an exported macro, and a crate without the statement.
  An item can be reached from outside only through the crate's root, so a root whose items are all hidden hides the crate.

**The changelog's header** points to this policy and to the contract's page.

## 23. Acceptance demonstrations

The demonstration of each milestone is recorded in [Baseline and milestones](./milestones.md#acceptance-demonstrations).

---

## 24. Requirements coverage

Every requirement and the sections of this document that carry it.
A section is listed when its text names the requirement.
A section marked `*` satisfies the requirement without naming it.
"Internal" marks a requirement with no externally visible form: tests and inspection verify it.

| Requirement | Sections |
|---|---|
| REQ-ARCH-001 | Internal |
| REQ-ARCH-002 | Internal |
| REQ-ARCH-003 | Internal |
| REQ-ARCH-004 | §3 |
| REQ-ARCH-005 | §1.1, §3 |
| REQ-ARCH-006 | §1.1\* |
| REQ-ARCH-007 | §12 |
| REQ-ARCH-008 | §13.1, §20 |
| REQ-ARCH-009 | §19.5 |
| REQ-TASK-001 | §4 |
| REQ-TASK-002 | §5, §7.1 |
| REQ-TASK-003 | §5\* |
| REQ-TASK-004 | §5.4 |
| REQ-TASK-005 | §4 |
| REQ-TASK-006 | §4 |
| REQ-TASK-007 | §1.1, §5.2 |
| REQ-TASK-008 | §5.2\* |
| REQ-TASK-009 | §5.2\* |
| REQ-TASK-010 | §5.3\* |
| REQ-TASK-011 | §5.1\* |
| REQ-TASK-012 | §5.4 |
| REQ-TASK-013 | §4, §19.4, §20 |
| REQ-TASK-015 | §4, §5.1, §15.1 |
| REQ-DEC-001 | §4, §6.1 |
| REQ-DEC-002 | §6.2 |
| REQ-DEC-003 | §15.4, §20 |
| REQ-DEC-004 | §1.1, §6.3 |
| REQ-DEC-005 | §6.3\* |
| REQ-DEC-006 | §6.3\* |
| REQ-DEC-007 | §6.3, §20 |
| REQ-DEC-008 | §6.4 |
| REQ-DEC-009 | §6.4\* |
| REQ-DEC-010 | §6.5 |
| REQ-DEC-011 | §5.1 |
| REQ-DEC-012 | §6.1\* |
| REQ-CAP-001 | §21.2\* |
| REQ-CAP-002 | §9.1 |
| REQ-CAP-003 | §9.2 |
| REQ-CAP-004 | §4 |
| REQ-CAP-005 | §4 |
| REQ-CAP-006 | §9.3 |
| REQ-CAP-007 | §9.3 |
| REQ-CAP-008 | §15.1\* |
| REQ-CAP-009 | §9.2 |
| REQ-CAP-010 | §9.2 |
| REQ-APR-001 | §9.2\* |
| REQ-APR-002 | §1.1, §10.1 |
| REQ-APR-003 | §10.1 |
| REQ-APR-004 | §10.2 |
| REQ-APR-005 | §10.2 |
| REQ-APR-006 | §10.2, §20 |
| REQ-APR-007 | §4, §10.1, §10.4 |
| REQ-APR-008 | §10.4 |
| REQ-APR-009 | §10.2\* |
| REQ-APR-010 | §4, §10.3 |
| REQ-TOOL-001 | §11\* |
| REQ-TOOL-002 | §7.2 |
| REQ-TOOL-003 | §11 |
| REQ-TOOL-004 | §14.3\* |
| REQ-TOOL-005 | §7.5\* |
| REQ-TOOL-006 | §11.1 |
| REQ-TOOL-007 | §7.4\* |
| REQ-TOOL-008 | §1.1 |
| REQ-TOOL-009 | §7.5 |
| REQ-TOOL-010 | §1.1, §7.5, §20 |
| REQ-SBX-001 | §1.1, §12 |
| REQ-SBX-002 | §12, §20 |
| REQ-SBX-003 | §7.4, §12 |
| REQ-SBX-004 | §1.1, §12 |
| REQ-SBX-005 | §12, §20 |
| REQ-SBX-006 | §12 |
| REQ-SBX-007 | §12 |
| REQ-SBX-008 | §12 |
| REQ-SBX-009 | §12 |
| REQ-SBX-010 | §12 |
| REQ-SBX-011 | §12 |
| REQ-SBX-012 | §12 |
| REQ-CONF-001 | §13.2 |
| REQ-CONF-002 | §13.2\* |
| REQ-CONF-003 | §1.1, §13.4 |
| REQ-CONF-004 | §1.1, §20 |
| REQ-CONF-005 | §13.3 |
| REQ-CONF-006 | §13.5, §20 |
| REQ-CONF-007 | §13.5, §21.2 |
| REQ-CONF-008 | §13.5 |
| REQ-CONF-009 | §13.2\* |
| REQ-CONF-010 | §19.5 |
| REQ-CONF-011 | §13.3, §13.5 |
| REQ-CONF-012 | §13.3 |
| REQ-CONF-013 | §19.3 |
| REQ-WS-001 | §14.1 |
| REQ-WS-002 | §14.2 |
| REQ-WS-003 | §14.2 |
| REQ-WS-004 | §7.3, §14.3, §20 |
| REQ-WS-005 | §14.3 |
| REQ-WS-006 | §4, §14.4 |
| REQ-WS-007 | §1.1, §4, §6.4, §14.5 |
| REQ-WS-008 | §14.6, §20 |
| REQ-WS-009 | §14.6 |
| REQ-WS-010 | §14.4 |
| REQ-WS-011 | §14.2 |
| REQ-WS-012 | §4, §17.1 |
| REQ-WS-013 | §14.6 |
| REQ-WS-014 | §14.6 |
| REQ-CTX-001 | §15 |
| REQ-CTX-002 | §15, §15.2, §15.4 |
| REQ-CTX-003 | §15, §15.3, §15.4 |
| REQ-CTX-004 | §6.4, §15, §15.3 |
| REQ-CTX-005 | §15 |
| REQ-CTX-006 | §8, §15 |
| REQ-CTX-007 | §15, §15.3 |
| REQ-CTX-008 | §15 |
| REQ-CTX-009 | §8, §15 |
| REQ-CTX-010 | §15, §15.3 |
| REQ-PERS-001 | §16.1, §20 |
| REQ-PERS-002 | §16.1\* |
| REQ-PERS-003 | §1.1, §16.2 |
| REQ-PERS-004 | §16.2 |
| REQ-PERS-005 | §16.1 |
| REQ-PERS-006 | §16.3, §21.3 |
| REQ-PERS-007 | §1.1, §16.3, §20 |
| REQ-PERS-008 | §1.1, §7.2, §7.5, §19.2 |
| REQ-PERS-009 | §16.2 |
| REQ-PERS-010 | §16.4 |
| REQ-PERS-011 | Internal |
| REQ-PERS-012 | §16.1 |
| REQ-PERS-013 | §4, §14.1, §16, §17.1, §19.5 |
| REQ-PERS-014 | §19.5 |
| REQ-PERS-015 | §19.4, §20 |
| REQ-SCHED-001 | §19.5 |
| REQ-SCHED-002 | §6.1 |
| REQ-SCHED-003 | §13.1 |
| REQ-SCHED-004 | §4\* |
| REQ-SCHED-005 | §5.1 |
| REQ-SCHED-006 | §19.3 |
| REQ-SCHED-007 | §19.3 |
| REQ-SCHED-008 | §19.5 |
| REQ-OBS-001 | §17.1 |
| REQ-OBS-002 | §4 |
| REQ-OBS-003 | §4, §17.2 |
| REQ-OBS-004 | §17.3 |
| REQ-OBS-005 | §16.4\* |
| REQ-OBS-006 | §4 |
| REQ-OBS-007 | §17.1 |
| REQ-OBS-008 | §17.2 |
| REQ-OBS-009 | §17.2, §19.3 |
| REQ-OBS-010 | §17.2, §19.4 |
| REQ-SEC-001 | Internal |
| REQ-SEC-002 | §1.1 |
| REQ-SEC-003 | §21.1 |
| REQ-SEC-004 | §21.2 |
| REQ-SEC-005 | Internal |
| REQ-SEC-006 | §12\* |
| REQ-SEC-007 | §2 |
| REQ-SEC-008 | §14.1\* |
| REQ-SEC-009 | §6.3\* |
| REQ-SEC-010 | §4, §17.1, §19.1, §20 |
| REQ-SEC-011 | §20.1\* |
| REQ-SEC-012 | Internal |
| REQ-SEC-013 | Internal |
| REQ-SEC-014 | Internal |
| REQ-SEC-015 | §1.1 |
| REQ-SEC-016 | §18, §19.5, §20 |
| REQ-PRIV-001 | §8 |
| REQ-PRIV-002 | §14.2\* |
| REQ-PRIV-003 | §13.2\* |
| REQ-PRIV-004 | §17.3\* |
| REQ-PRIV-005 | Internal |
| REQ-PRIV-006 | §16.4\* |
| REQ-MDL-001 | §3\* |
| REQ-MDL-002 | §19.1\* |
| REQ-MDL-003 | §20 |
| REQ-MDL-004 | §15.4 |
| REQ-MDL-005 | §19.1 |
| REQ-MDL-006 | §17.2\* |
| REQ-MDL-007 | §1.2\* |
| REQ-MDL-008 | §3\* |
| REQ-MDL-009 | §15.4, §19.1 |
| REQ-MDL-010 | §4, §19.1, §20 |
| REQ-MDL-011 | §19.6 |
| REQ-MCP-001 | §11.1 |
| REQ-MCP-002 | §20 |
| REQ-MCP-003 | §11.1\* |
| REQ-MCP-004 | §11.1 |
| REQ-MCP-005 | §11.1\* |
| REQ-MCP-006 | §11.1\* |
| REQ-MCP-007 | §11.1\* |
| REQ-MCP-008 | §11.1\* |
| REQ-MCP-009 | §11.1\* |
| REQ-MCP-010 | §11.1 |
| REQ-CFG-001 | §19.1 |
| REQ-CFG-002 | §19.1 |
| REQ-CFG-003 | §19.1 |
| REQ-CFG-004 | §19.1 |
| REQ-CFG-005 | §19.1 |
| REQ-CFG-006 | §19.1 |
| REQ-CFG-007 | §19.1, §19.3, §19.4, §22 |
| REQ-CLI-001 | §19.2 |
| REQ-CLI-002 | §19.2 |
| REQ-CLI-003 | §19.2 |
| REQ-CLI-004 | §19.2 |
| REQ-CLI-005 | §4, §19.2, §19.5 |
| REQ-CLI-006 | §19.2 |
| REQ-CLI-007 | Internal |
| REQ-CLI-008 | §19.5, §20 |
| REQ-CLI-009 | §19.2 |
| REQ-CLI-010 | §19.2, §19.6 |
| REQ-CLI-011 | §19.2, §19.6 |
| REQ-CLI-012 | §19.2, §19.6 |
| REQ-PLAT-001 | Internal |
| REQ-PLAT-002 | §22.1 |
| REQ-PLAT-003 | §13.4\* |
| REQ-PLAT-004 | §14.2 |
| REQ-ENG-001 | Internal |
| REQ-ENG-002 | Internal |
| REQ-ENG-003 | Internal |
| REQ-ENG-004 | §20.1\* |
| REQ-ENG-005 | Internal |
| REQ-ENG-006 | Internal |
| REQ-ENG-007 | §22.1 |
| REQ-ENG-008 | §22.2 |
| REQ-ENG-009 | §22.3 |
| REQ-ENG-010 | §22.4 |
| REQ-TEST-001 | Internal |
| REQ-TEST-002 | Internal |
| REQ-TEST-003 | Internal |
| REQ-TEST-004 | Internal |
| REQ-TEST-005 | Internal |
| REQ-TEST-006 | Internal |
| REQ-TEST-007 | Internal |
| REQ-TEST-008 | Internal |
| REQ-TEST-009 | Internal |
| REQ-TEST-010 | Internal |
| REQ-TEST-011 | Internal |
| REQ-TEST-012 | Internal |
| REQ-TEST-013 | Internal |
| REQ-TEST-014 | Internal |
| REQ-TEST-015 | Internal |
| REQ-TEST-016 | Internal |
| REQ-TEST-017 | Internal |
| REQ-TEST-018 | §13.5 |
| REQ-MAIN-001 | §22, §22.6 |
| REQ-MAIN-002 | §16.1, §22 |
| REQ-MAIN-003 | Internal |
| REQ-MAIN-004 | Internal |
| REQ-MAIN-005 | Internal |
| REQ-MAIN-006 | §17.2, §19.5, §21.3, §22, §22.6 |
