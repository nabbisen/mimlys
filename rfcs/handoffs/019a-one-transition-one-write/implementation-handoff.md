# Handoff 019a — One transition, one write; a creation whole or absent (release 0.16, phase 1)

**Status (2026-12-14): items 1 to 3 landed at `34d4680`** (#316; `.git-exclude/reviewed/handoff-019a/README.md`). **019a-2 is open** (below).

**RFC.** [RFC 019](../../accepted/019-the-contract-kept.md), decisions 1 and 2. **From.** The scope of 0.16 (`ROADMAP.md`, "Release 0.16"), authorized by the owner on 2026-12-14.

**Specification** (amended before this handoff):
- **REQ-PERS-003:** a transition and its events are one transaction; a creation is whole or absent.
- **External design §16.2:** the line "Each line is one transaction…", and the new paragraph "A creation".

**Purpose.**
- **Today a crash can leave a state that no event records.** A task can be in `waiting_user` or `completed` with no `task.state_changed`, and `events` then tells a different story from `task show`.
- **A crash can also leave a `created` task without its base snapshot.** That task fails much later, at `promote`, with "not found: base snapshot".
- Both are carried since M1 and 0.14. This handoff makes each transition, and each creation, one durable unit.
- **Why now:** `Persistence` is part of the adapter SPI, which 1.0 freezes (RFC 019 decision 8). Its signatures change now or not before 2.0.

**Embargo:** none.

## Today

As read on `main` at `076d3e2` (0.15.0). Check each against today's `main`.

**A transition, then its event in a second transaction.**

| Where | The transition's write | Then, separately |
|---|---|---|
| `runtime/loop_.rs:2541-2570` (`finish_step_into`) | `record_step_outcome` (step, task, `step.finished`) | `append_event(task.state_changed)` at 2563 |
| `runtime/loop_.rs:1112-1132` | `record_approval_request` | `append_event` at 1126 (the task's change to `waiting_user`) |
| `runtime/control.rs:1417-1436` (`approve`) | `record_approval_decision` | `append_event(state_changed)` at 1431 |
| `runtime/control.rs:1500-1515` (`reject`) | `close_action` | `append_event` at 1511 |
| `runtime/control.rs:1555-1580` (`answer`) | `record_question_update` | `append_event` at 1572 |
| `runtime/control.rs:about 1800-1815` (revoke) | `close_action` | `append_event` at 1810 |

- **Already right:**
  - `finish_plan_step` (`control.rs:2104-2147`) and `request_plan_approval` (`loop_.rs:1144-1187`) pass their events to `record_plan_step(…, &[EventRecord])` (`mimlys-persist/src/store.rs:1049`), one transaction;
  - `persist_task` uses `record_task_transition`.
- **Standalone events, not a transition's** (keep them as they are, unless your reading finds otherwise):
  - `task.admission_changed` (`loop_.rs:1638`, `:1722`);
  - `runtime.started` and `runtime.stopped` and the servers' events (`runtime.rs:1048-1091`);
  - `decision.received` (`loop_.rs:891`, `:1365-1410`);
  - `tool.unpinned` (`loop_.rs:464`, `:493`).
- **After a file operation, not a store write:**
  - `workspace.rollback` (`control.rs:723`, `loop_.rs:2438`) and `workspace.unreadable` (`loop_.rs:2286`) record something done to files, which no transaction can hold;
  - they stay after the operation.

**A creation in several transactions** (`control.rs:615-690`):
1. `create_task` (row, grants, `task.created`).
2. `append_event(workspace.materialized)`.
3. `append_event(tool.pinned)` per import.
4. The providers' events.
5. `record_workspace_state(Active)`.
6. Then the base: `record_snapshot` of a fork's prepared base, or `take_snapshot(Base)` of the copy.

- **A kill between 1 and 6** leaves a `created` task with no base.
- **Recovery** (`mimlys-persist/src/recovery.rs:148`) looks only at `running` and `recovering`.
- **No CONS rule** checks a base.
- **`base_snapshot()`** (`runtime/read.rs:523-540`) answers `NotFound { what: "base snapshot" }`.

## Items

1. **One transition, one write (REQ-PERS-003; §16.2).**
   - **Every row of the table above commits its events in the transaction of its transition.** The shape is yours. One way: the `record_*` calls take `&[EventRecord]`, as `record_plan_step` does, and the caller passes `step.finished` with `task.state_changed`.
   - **`Persistence` (the trait in `mimlys-core/src/spi.rs`), its SQLite implementation, and the test fakes** all change together. `Persistence` is in the adapter SPI (external design §3): keep the trait's shape simple and uniform, because 1.0 freezes it (RFC 019 decision 8).
   - **Read every other `append_event` call** in `mimlys-core/src/runtime*`. In the review request, class each one: a transition's event (made one write), standalone, or after a file operation. A case that fits none comes back as a question.
   - **The order of events is unchanged.** Each event's sequence number and content are as today; only the number of transactions changes.
2. **A creation whole or absent (REQ-PERS-003; §16.2, "A creation").**
   - **One transaction:** the task's row, its grants, `task.created`, `workspace.materialized`, `tool.pinned`, the workspace's state and the starting snapshot's row.
   - **For a copy,** prepare its base snapshot (objects and manifest written and synced, under the snapshot journal) before the transaction, as a fork's base already is.
   - **The providers' events** (servers started for the import) may stay outside: they record processes, not the task. Say what you chose.
   - **A creation that fails or is killed before the transaction** leaves what a refused creation leaves:
     - the workspace copy, listed by `task prune` as `no task: left by a refused creation`;
     - snapshot files, which the journal undoes at recovery (§16.3).
   - Check that both really happen. Nothing new is deleted automatically (REQ-PERS-010).
   - **A task an older store already holds without its starting snapshot.** Every command that needs that snapshot (`promote`, `promote --patch`, a plan check, `rollback` with no snapshot named, a fork from it) says, with the kind `state`: `task <id> has no base snapshot: its creation was interrupted (by a release before 0.16). Cancel it and delete it: mimlys task cancel <id>, then mimlys task delete <id>`. It never says `not found`.
3. **The book and the CHANGELOG.**
   - `docs/src/reference/cli.md:240-245` ("the task is there (`created`, …)"): a task is there only whole. Say what a second signal can leave in each mode, from what the code now does.
   - `docs/src/reference/storage.md`, if it describes a creation's writes.
   - **The CHANGELOG's Unreleased section** (create it):
     - a transition and its events are one write;
     - a creation is one write;
     - the new message for a task without its base;
     - for integrators, the `Persistence` trait's changed signatures.

## Tests

- **REQ-PERS-003, a transition:** for each row of the table, with crash injection (`mimlys-persist/src/crash.rs`, `MIMLYS_CRASH_AT`, REQ-TEST-007; add points where a write has none), kill at the transition's write and after it. Then reopen and check:
  - either neither the state nor its events are there, or both are;
  - `events` and `task show` agree on the task's state at every injection point.
- **REQ-PERS-003, a creation:**
  - Kill at each point of the creation, copy and fork, embedded and served. After reopening: no task without its starting snapshot.
  - `task prune` lists and removes the copy left behind.
  - The snapshot journal leaves no files.
- **The older store:** a store fixture with a `created` task and no base snapshot (made by writing the rows directly, as the newer-store fixtures do). `promote`, `promote --patch` and `rollback` give the message of item 2 with kind `state`, and `task cancel` then `task delete` remove it.
- **The order of events:** an existing end-to-end test's event sequence is unchanged (sequence numbers and names).

## Mutations

Run each, and report what fails:
1. `task.state_changed` written in its own transaction again, at the step's end;
2. the approval decision's event written after its row, in its own transaction;
3. the base snapshot's row committed after the task's row, in its own transaction;
4. the message for a task without its base replaced by the old `not found`.

## Return

- **The review request** at `.git-exclude/review-requests/019a-one-transition-one-write/README.md`, citing RFC 019 and the specification above.
- **What it holds:**
  - the class of every `append_event` call (item 1);
  - the creation's transaction, and what stays outside it, with why;
  - the `Persistence` trait before and after;
  - the mutations' results;
  - CI's run with every skip counted against its baseline.
- **Open PRs and branches** named, with why each is open (the common rules).

## After review: 019a-2

**Status (2026-12-14):** open. **From.** The review of 019a (`.git-exclude/reviewed/handoff-019a/README.md`), which answers the request's four questions. Question 1 is this section's work.

**Specification** (amended before this section): REQ-PERS-003, the sentence "A person's verb that ends pending work is one write"; external design §16.2, the same sentence.

**Purpose.**
- After 019a, every state has its event. But `reject`, a revoke that withdraws an approval in use, and `task cancel` are still several writes:
  - the approval's decision;
  - each action's end;
  - the step's outcome with the task's state.
- **A kill between them** leaves a task `waiting_user` with its approval decided and nothing pending.
  - `approve`, `reject` and the expiry then have nothing to act on, and only `task cancel` gets the task out.
  - A person who rejected an action, expecting the model to be told, loses the task instead.
- This is the defect 019a was for, at the scale of a verb rather than a row.
- **Why now:** it widens `Persistence`, which 1.0 freezes.

### Items

1. **One write per verb that ends pending work.**
   - **`reject`:** the approval's decision, the action's terminal status (`action.finished`), the step's outcome and the task's new state, with `approval.decided`, `action.finished`, `step.finished` and `task.state_changed`, in that order, in one transaction.
   - **A revoke that withdraws an approval in use** (`rebind_pending_approval`, the `used_by` branch): the same, with `approval.invalidated` in place of `approval.decided`.
   - **`task cancel` with no step in flight** (`cancel_idle_task`): the pending approval invalidated, every action it ends and their steps, and the task `cancelled`, with their events, in one transaction. This is the shape the plan's wait already has (`finish_plan_step`).
   - **A question** a cancel leaves pending: say what the code does with it today. If it is written in its own transaction, it joins the write.
   - **The shape is yours.** One method that takes the task, the approvals, the actions, the steps and the events of one verb serves all three, and keeps `Persistence` small. Do not add one method per verb.
   - **What the three verbs leave once committed, and the order of events, are unchanged.** Only the number of transactions changes.
2. **A task an older release left stuck.** A store from 0.15 can hold a task `waiting_user` whose approval was decided and that has nothing pending.
   - Say what `approve`, `reject`, `task show` and `status` answer on it today.
   - Where one of them is not plain, it says, with the kind `state`: `task <id> waits for a decision that was already made: its last write was interrupted (by a release before 0.16). Cancel it: mimlys task cancel <id>`.
   - `task cancel` must work on it. Test it.
3. **The CHANGELOG** (Unreleased, Fixed): the three verbs are one write each. **For integrators:** `Persistence`'s change.

### Tests

- **REQ-PERS-003, a verb:** for `reject`, the revoke and `task cancel` (with an approval pending, and with an action running when the cancel's step has ended), kill at each commit point of the verb, before and after. After reopening, either the task is as before the verb, with its approval pending, or the verb is whole. Use the kill test of 019a (`one_write_tests.rs`), which now has rows for these.
- **The older store:** a fixture with a task `waiting_user` whose approval is decided and nothing pending, made from the binary as in 019a. Check the messages of item 2, and that `task cancel` then `task delete` work.
- **The order of events:** 019a's golden list is unchanged for the three verbs.

### Mutations

Run each, and report what fails:
1. `reject`'s approval decision written in its own transaction again;
2. `task cancel`'s approval invalidation written in its own transaction again;
3. the revoke's `action.finished` written after the step's outcome, in its own transaction.

### Return

- **The review request** at `.git-exclude/review-requests/019a-2-one-write-per-verb/README.md`, with:
  - the `Persistence` trait before and after;
  - what item 2 found today, before and after;
  - the mutations' results;
  - CI's run with every skip counted against its baseline.
- **Open PRs and branches** named, with why each is open.
