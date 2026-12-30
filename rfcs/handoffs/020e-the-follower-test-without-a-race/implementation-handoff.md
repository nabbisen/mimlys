# Handoff 020e: the follower test without a race

**Status:** done (#354, `84dfdcc`, 2026-12-31). 0.17.1 is released with it. Opened 2026-12-30. [RFC 020](../../done/020-current-dependencies-and-the-panic-rule.md), decision 2 as its Amendment 1 says (a daemon's client gets the error a lost answer gives, never a hang). A test's defect, found on 021c's CI; **the program is not changed** unless item 1 finds that it must be, and then you stop and say so.
**Base.** `main` at the commit that carries this handoff.

## What failed

CI run 52630657027 (PR 351, 021c, a change of documentation and comments), `check (ubuntu-latest)`, the step "the suite served by a daemon":
`a_panic_in_a_running_tasks_own_transaction_ends_the_follower_and_the_next_start_recovers_it` (`crates/mimlys/tests/daemon_panic_rule.rs`, test (e)) failed at its assertion that the error names `mimlys daemon start`. The message was the other true one: "the request was sent to the daemon and its answer was lost (no daemon answers): it may have taken effect … `mimlys daemon restart` starts it again" (`messages/daemon.rs`, `daemon_answer_lost`). The same test passed on PR 352 and on `main`.

## Why, as the architect reads it (confirm it first)

- The seam `store_lock#3` panics at the **third store transaction after the seam is armed, counted across the whole process** (`mimlys-core/src/debug_seam.rs`, `reached`; `mimlys-persist/src/store.rs:94`).
- Which transaction is third depends on the order of the daemon's threads. When it falls inside the handling of `run`'s request, before its answer reaches the client, the client is told that the answer was lost (`client.rs:138`). When it falls in the driver's step, after the answer, the client is following and is told that the daemon ended under it (`client.rs:481`).
- **Both outcomes are right** for the program (RFC 020 Amendment 1: never a hang, `unavailable`, `component: "daemon"`). The test is wrong to require one of them by chance.

## Items

1. **Read first,** and write it in the request: which transaction is the third on each path (the transactions are named: `self.transaction("create_task", …)`, `"task_transition"`, `"step_started"`, …), and whether anything else (an event, a registry write, another thread) can take a transaction between them. If the program can hang, or can lose a task, on either path, stop: that is a defect of the program, not of the test.
2. **Make the test decide by state** (repository guards' timing rule: a test never decides by a short elapsed time). The follower's path must be covered every time, not by chance. For example: a seam that names the transaction by its point (`store_lock:step_started`, as `panic_at_when_armed_kind` does for a request's kind), placed where the driver reaches it only after `run`'s answer has been written. Choose the place by item 1's reading, and say why it comes after the answer on every order of the threads. If no place is certain, the test waits for a state (the client following) before the seam may fire, through a seam of test builds only.
3. **Cover the other path too**, as its own test: a panic inside the handling of `run`'s request, before its answer, gives `unavailable`, `component: "daemon"`, the "answer was lost" message, no hang, and the next start recovers the task.
4. **Show the race closed:** run test (e) 200 times locally (by the thermal rule: one at a time, `nice`, `taskset`), and say how many passed; and a mutation for each test (the seam moved to the other path) that makes it fail.

## Checks

`cargo test -p mimlys --features test-bins --test daemon_panic_rule` (the suite served by a daemon, as CI runs it), on Linux; CI for macOS and Windows. The skip baselines unchanged.

## What to return

`.git-exclude/review-requests/020e-the-follower-test-without-a-race/README.md`: item 1's reading, with lines; the two tests; the 200 runs; the mutations; CI on the head.
