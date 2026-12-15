# Handoff 019a — One transition, one write; a creation whole or absent (release 0.16, phase 1)

**Status (2026-12-14): items 1 to 3 landed at `34d4680`** (#316; `.git-exclude/reviewed/handoff-019a/README.md`). **019a-2 landed at `aa26b65`** (#317; `.git-exclude/reviewed/handoff-019a-2/README.md`). **019a-3 landed at `2976797`** (#318; `.git-exclude/reviewed/handoff-019a-3/README.md`). **019a-4 (tests only) is reviewed, Go** (#319; `.git-exclude/reviewed/handoff-019a-4/README.md`), and lands once rebased on `50b72db` and green.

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

**Status (2026-12-14):** landed at `aa26b65` (#317). **From.** The review of 019a (`.git-exclude/reviewed/handoff-019a/README.md`), which answers the request's four questions. Question 1 is this section's work.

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

## After review: 019a-3

**Status (2026-12-15):** landed at `2976797` (#318). **From.** The review of 019a-2 (`.git-exclude/reviewed/handoff-019a-2/README.md`), which answers the request's three questions and the lead's four points.

**Specification** (amended before this section):
- **REQ-PERS-003:** a question that a cancel ends is `withdrawn` in the same write; a request asked again because the grant set changed is one write.
- **External design §10.2:** the record's `invalidation?` field, and the cancel's reason `task_cancelled`.
- **External design §10.3:** the question's status `withdrawn`.
- **External design §16.2:** the sentences on the cancel's question and on the request asked again.
- **External design §17.1:** the event `question.withdrawn`.

**Purpose.**
- **The request asked again is still two writes.** A `grant`, or a revoke of a grant the action did not use, changes the grant set while an approval waits. `rebind_pending_approval` then writes the old request `invalidated`, and in a second transaction the new request. A kill between the two leaves the task 019a-2 removed elsewhere: `waiting_user`, its approval withdrawn, nothing pending.
- **A cancel leaves its question `pending`.** The task is `cancelled`, but the question's row still says it waits, and no event ends it. Nothing reads it today, so nobody sees it. But `load_questions` and the store tell a story that `task show` does not: a cancelled task still waiting for an answer. The integrity check already counts such a row as a fault under a `completed` task (CONS-01).
- **A cancel records a reason that is not true.** `task cancel` invalidates the pending approval with `grants_changed`, though no grant changed.
- **The stuck task's view.** On a task that a 0.15 store left stuck, `task show` says `waiting for your approval` and shows no card. A person then tries `approve` and only then learns what to do.
- **Why now:** the first three widen or fix what 1.0 freezes: `Persistence`, the question's statuses, the events, and the approval's reasons. Adding them after 1.0 would break a reader that matches every value.

### Items

1. **The request asked again is one write.** In `rebind_pending_approval`'s re-request branch, commit the old request `invalidated` and the new request in one transaction, with `approval.invalidated` then `approval.requested`.
   - **Do not add a method.** Give `record_approval_request` the requests as a slice (`approvals: &[ApprovalRequest]`): the request withdrawn first, when there is one, then the new one. Every other caller passes one.
   - The action's status check stays as it is.
2. **A cancel withdraws its question.** `task cancel` of a task that waits for a question writes the question `withdrawn`, the task `cancelled`, `question.withdrawn` and `task.state_changed`, in one transaction.
   - Use `record_question_update`: it already writes a question, the task and the events together.
   - Add `QuestionStatus::Withdrawn` (`withdrawn`) and the event `question.withdrawn{question_id}`, with the shapes of their neighbours.
   - **An older store's row stays as it is.** A question that a 0.15 cancel left `pending` is not rewritten. Nothing is changed without the user's command, and nothing reads that row.
   - A reader of 0.15 meets the new status as any unknown value, kept by name and marked (external design §22). Say what it shows.
3. **A cancel's reason is `task_cancelled`.** Add `InvalidationReason::TaskCancelled` and use it in `cancel_idle_task`. Old records keep `grants_changed`.
4. **`task show` on the stuck task** prints one line under the state, in its text form only: `its approval was already decided: its last write was interrupted (by a release before 0.16). Cancel it: mimlys task cancel <id>`.
   - The condition: the task waits for an approval, and no approval in the store is `pending` or `approved`. `read.rs` already loads both.
   - **`--json` and `status` do not change.** `--json` shows the store as it is, and `approve` and `reject` already answer with the kind `state`.
5. **A cancel's steps end `cancelled`, counted in the cancelled task.**
   - Today `cancel_idle_task` passes `end_action` the task as it was before the cancel, then writes `next`, which it computed before the counters. Two things follow:
     - the steps it ends are not in the cancelled task's counters;
     - a task that is `running` (a stop noted for a step's end, or `StopAnyway`) can see a step end `halted` by a budget, under a task that is `cancelled` with no halt recorded.
   - Pass `end_action` the cancelled task, and carry the task each call returns into the next one. The budget halt applies only to a `running` task, so it no longer arises.
   - Write the last task returned, or `next` when nothing was ended.
6. **The CHANGELOG** (Unreleased):
   - **Fixed:** items 1 and 5. Remove the "Not covered" sentence that 019a-2 wrote.
   - **Changed:** items 2 to 4.
   - **For integrators:** `record_approval_request`'s slice, `QuestionStatus::Withdrawn`, `InvalidationReason::TaskCancelled`, and `question.withdrawn`.

**Not in this section, and why:**
- **`invalidate_pending` in `loop_.rs` stays three writes.** It runs inside a step that the loop holds, and recovery finds that step at the next start.

### Tests

- **REQ-PERS-003, the request asked again:** kill at `approval_request.before` and `.after` during a `grant`, and during a revoke of a grant the action did not use. After reopening, exactly one request is `pending`: the old one or the new one. The task waits for it, and `approve` acts on it. Add these rows to 019a's kill test.
- **REQ-PERS-003, the cancel's question:** kill at `question_update.before` and `.after` during a cancel of a task that waits for a question. Before: the task waits, the question is `pending`, and `answer` works. After: the task is `cancelled`, the question is `withdrawn`, and the events end with `question.withdrawn` and `task.state_changed`.
- **The reason:** a cancel with an approval pending records `invalidation: task_cancelled`.
- **The cancel's steps:** a `running` task with an action not ended and its budget one step from its end, cancelled: the step ends `cancelled`, the task is `cancelled` with the step counted, and no `halted` appears. The fake store suffices.
- **The view:** `task show` on the stuck fixture of 019a-2 (`stuck_decision.rs`) prints the line of item 4. `--json` does not change. A task that waits with its approval pending does not print the line.
- **The order of events:** 019a's golden list, with rows for the request asked again and for the cancel of a question.

### Mutations

Run each alone, and report what fails:
1. the request asked again written as two transactions again;
2. the cancel's question left `pending`;
3. the cancel's reason `grants_changed` again;
4. item 4's line printed on every task that waits for an approval.
5. the cancel passing `end_action` the task as it was before the cancel again.

### Return

- **The review request** at `.git-exclude/review-requests/019a-3-the-request-asked-again/README.md`, with:
  - the `Persistence` trait's change;
  - what a 0.15 reader shows for `withdrawn` and `task_cancelled`;
  - the mutations' results;
  - CI's run with every skip counted against its baseline.
- **Open PRs and branches** named, with why each is open.

## After review: 019a-4 (tests only)

**Status (2026-12-15):** reviewed, Go (#319); lands once rebased on `50b72db` and green. **From.** The review of 019a-3 (`.git-exclude/reviewed/handoff-019a-3/README.md`). Two of my mutations survived. Each is a test the code needs, not a defect in it. **No spec change.**

**Purpose.**
- **`task show`'s silence for an unreadable approval is untested.** 019a-3 added a condition: when the task has an approval record this release cannot read, `task show` prints no line. I accepted it, because that record might be the pending request, and "Cancel it" would then be advice that loses the task. If the condition were dropped, no test would fail.
- **A withdrawn question's time is untested.** `Question::withdraw` sets `answered_at`, which the record's documentation now calls "when answered, expired or withdrawn". If it stopped setting it, no test would fail.

### Items

1. **`task show` with an unreadable approval record.**
   - Set up a task that waits for an approval with none `pending` or `approved`. Add a raw approval record of a newer release (`FakePersistence::hold_raw` with `RecordKind::Approval`).
   - The view's `decision_already_made` must be `false`.
   - Without the raw record, it must be `true`.
   - A core test is enough.
2. **`Question::withdraw`.**
   - It sets `status` to `withdrawn` and `answered_at` to `now`.
   - On a question that is not `pending` (answered, expired or withdrawn already), it returns `NotPending` and changes nothing.

### Mutations

Run each alone, and report what fails:
1. `read.rs`: the condition on unreadable approval records removed.
2. `Question::withdraw`: `answered_at` not set.

### Return

- **The review request** at `.git-exclude/review-requests/019a-4-two-tests/README.md`, with the mutations' results and CI's run with every skip counted against its baseline.
- **Open PRs and branches** named, with why each is open.
- **019a-4 can go in the same PR as 019b's first commits, or alone.** Say which.
