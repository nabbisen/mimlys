# Handoff 014e — Release candidate 0.14.0

**Status (2026-11-30): done.** The candidate landed at `45f03d0`, 014e-5 at `4ae60f1`, 014e-6 at `d748411`; 0.14.0 released from the architect's commit after them (`.git-exclude/reviewed/release-0.14.0/README.md`).

**Scope.** `ROADMAP.md`, "Release 0.14". Its three phases are landed on `main`:
- **phase 1:** 014a with 014a-5 (a long-lived process), and 014b to 014b-7 (the control API, request ids);
- **phase 2:** 014c to 014c-6 (the daemon on Linux and macOS);
- **phase 3:** 014d with 014d-5 (Windows, on-demand start, the book's page, `toolchain` through the daemon).

**The owner authorized preparing the release, its tag and its publish on 2026-11-29.** The tag, the publish and the GitHub release are the architect's, after the candidate's review.

**Model.** Handoff 015d (0.13.0). Nothing is private, so the candidate branch is pushed for CI as usual.

**The machine's limit:** the handoffs' common rule, nice 40 and the thermal guard. Read the temperature in its own command.

## 1. Before the candidate: one test

**`revoke --all` is never sent twice** (the lead's mutation of 014d-5, which survived every test).
- **The test:** a connection cut after `revoke --all` was sent (the seam `MIMLYS_DAEMON_CUT_ANSWER`). The client does not send it again, and says to run it again. Beside it, a cut `revoke <path>` is sent again once, under the same id.
- **Mutation:** `revoke --all` sent again. Say which test kills it.

## 1b. Before the candidate: two more, from the owner's re-review of 0.14 (2026-11-29)

**If you have begun the candidate already, do these first, on `main`, then cut it again.** External design §17.1, §17.2, §19.5 and REQ-CLI-005 were amended for them, and RFC 014 says why.

1. **A wait in the daemon's line is recorded and counted.**
   - **What is wrong:** a task that waits in a daemon's line leaves no event. When the wait is over, nothing in `events` explains why the task started late, while a wait for an admission slot or for the engine is recorded (`task.admission_changed`). RFC 014's decision 10 promised "wait per task" in the metrics, and nothing delivered it.
   - **Change:**
     - **the event** `task.line_changed{state: waiting | started | left, behind?, waited_ms?}`: `waiting` when the task joins the line, naming the task ahead; `started` when it leaves the line by starting; `left` when a cancel, pause, delete or `stop` takes it out. Both of the last two carry how long it waited;
     - **the metrics** `line_wait_ms` and `line_waits`, beside `admission_wait_ms` and `admission_waits`, per task with `--task` and over all tasks;
     - **not metrics:** the line's length and the clients connected stay `daemon status`'s.
   - **Check:** 0.13.0 reads a store with `task.line_changed` (an event it does not know, shown by name, 004e's rule).
   - **Tests:** each state, through a real daemon; the metrics' counts. **Mutation:** the event not written when a task joins the line.
2. **Closing the terminal pauses an embedded task** (REQ-CLI-005, amended).
   - **What is wrong:** nothing handles the terminal's hangup. Closing the terminal of an embedded `run` kills the process, and the next command finds the task `running` and recovers it (`halted` `recovered`, an action in flight rolled back). The book said "stops the task", which is softer than what happens.
   - **Change:**
     - **Unix:** the hangup (SIGHUP) is a stop signal with the first signal's rules: no new action, a pause at the boundary, the irreversible action waited for, within LIM-O1. Standard output may be gone by then, and a write to it ends quietly (REQ-CLI-009).
     - **Windows:** the console's close (`CTRL_CLOSE_EVENT`) is the same, within the time Windows gives a process. Say how long that is, and what happens to a task whose step does not end in it.
   - **The book's page** already says "pauses the task at its next boundary". Make it true.
   - **Tests:** an embedded `run` whose terminal is hung up (a pseudo-terminal closed, as `stop_at_prompt` does) leaves the task `paused`, not `running` or `halted`. **Mutation:** the hangup not handled.

## 2. Versions and the CHANGELOG

- **Versions:** make every crate `0.14.0`, with every inter-crate pin and `Cargo.lock` agreeing.
- **The section:** `## [0.14.0] - <date of the green run>` holds "Unreleased".
- **`### Security` leads.**
  - **What 0.14 adds:** a new local surface, the daemon's socket and pipe (THR-39). Say what guards it, in a user's words: only your account reaches it, both ends check each other, the daemon refuses its own tree, and a changed configuration or secret is refused. State the residual.
  - **What 0.14 fixes:** say whether any fix of 0.14 closes a vulnerability of 0.13.0, from the review files of 0.14 (`handoff-014a` to `handoff-014d-5`; not `audit-*` or `scope-*`). If none does, say so in one sentence, and do not invent one.
- **"Changed" leads with what an upgrading user meets first:**
  - the daemon is opt-in, and nothing changes until you start one (`mimlys daemon start`, or `serve = "on_demand"`);
  - the worker now leads a session of its own in both modes;
  - closing the terminal of an embedded command pauses its task, as Ctrl-C does (1b, item 2);
  - a wait in a daemon's line is recorded (`task.line_changed`) and counted (`line_wait_ms`, `line_waits`) (1b, item 1);
  - events carry `request_id`, `workspace.promotion_failed` carries `error_kind` and `error_detail`, and a first stop signal during a step writes one `task.pause_requested`;
  - `status` lists tasks that have not started;
  - LIM-O2's register row says `fixed` (it was never configurable).
- **The versions sentence:**
  - `CONFIG_VERSION` 2, with the new keys `daemon_idle` and `serve` additive;
  - `SCHEMA_VERSION` 4, `EVENT_SCHEMA_VERSION` 2, `ACTION_SCHEMA_VERSION` 2, `RECORD_VERSION` 1 and the worker's `PROTOCOL_VERSION` 2, unchanged;
  - the daemon's frame version 1, new.

  Check each against the code at the candidate's head.
- **Going back to 0.13.0, checked with the real 0.13.0 binary,** as 015d did. Write down what happens:
  - on a store that 0.14 wrote: events with `request_id`, `error_kind`, `error_detail`, and `daemon.refused`, a word 0.13.0 does not know;
  - on a registry with a daemon's record;
  - with a 0.14 daemon running on the store;
  - with a configuration that has `daemon_idle` or `serve`. 0.13.0 refuses an unknown key, so the notes must say to remove them before going back.

## 3. Documents

- **`README.md`:** the release line, and "Upgrading from 0.13.0".
- **ROADMAP's status line:** 0.14.0 released. Its milestone table says M9 is in 0.14.
- **RFC 014 moves from `accepted/` to `done/`,** since it is delivered whole. Its Status line says so. DR-002's row in requirements §25 stays as amended.
- **The book's getting-started version sentence,** and every page a review file of 0.14 names.
- **The threat register's review row for 0.14 is the architect's;** leave it.

## 4. The gate

On the branch, under the machine's limit:
- fmt; clippy on Linux, and for macOS and Windows with the C compiler stubbed;
- `cargo test --workspace --all-features --no-fail-fast`, the signal tests alone;
- the served run (`MIMLYS_TEST_SERVED=1`);
- `cargo deny check`; the scripts; `mdbook build docs`;
- `cargo publish --workspace --dry-run` at 0.14.0 **on a clean registry cache**.

Then CI on the draft PR, every job:
- **the embedded skips:** 0 everywhere but windows-latest's 2;
- **`not served on …`:** against 014d-5's baseline (23, 23, 17, 20), each name with its reason;
- **the delegated step's clause lines** on the Ubuntu job;
- **the `interpreters` workflow.**

## 5. The release notes

`release-notes-0.14.0.md`, beside the request, built from the CHANGELOG:
- **Read this first:**
  - the daemon is opt-in, and how to start it;
  - going back to 0.13.0 (§2): the keys to remove, and that the daemon must be stopped first.
- **Install.**
- **What is new:**
  - a task followed, approved, answered or cancelled from any terminal;
  - `mimlys daemon start|stop|restart|status`, and `serve = "on_demand"`;
  - `--detach`;
  - one queue for your tasks.
- **Who can reach a daemon,** in a user's words, with THR-39's residual.
- **Changed, if you script mimlys:** the new JSON fields and events, and `status`'s mode line.
- **Platforms:** the daemon on all three; what Windows does differently (a named pipe; a killed daemon leaves no pipe).
- **Known limitations:**
  - the tests that cannot go through a daemon, and why, said once;
  - a process that leaves the daemon's tree is not caught;
  - the residuals of the threat register that still stand.

No security advisory, as for 0.10.0 to 0.13.0, unless you think the owner's reason no longer holds.

## 6. Return

`.git-exclude/review-requests/014e-release-0.14.0/README.md`, with the notes beside it. It holds:
- the branch's head and its commits;
- the CI runs, and the skip and `not served` lines;
- the gate's results;
- the dry run's tail;
- the 0.13.0 checks;
- anything you could not do.

The commands that push to `main`, tag, publish and create the release are not yours. Close your throwaway PRs and delete their branches when their result is in the request.

## After review: 014e-5 (before the tag)

The review of 2026-11-30 (`.git-exclude/reviewed/release-0.14.0/README.md`) approved the candidate's work and landed #245 and #246 by fast-forward (`main` = `45f03d0`). **The tag waits for this:** one defect in the candidate's code, which `main`'s CI caught and nobody read until this review.

1. **A stop signal before the follower listens kills the command** (`main`'s run `46251722403`, on `e1d1b03`, the minimum Rust version).
   - **What happened:** `m6a_host_tools::req_cli_005_one_stop_signal_cancels_a_model_request_that_outlasts_the_grace` failed. The command ended **by** the SIGINT (`unix_wait_status(2)`), not by its own pause. The test waits for `step.started`, then sends the signal.
   - **The cause** (read in the code): since 014b the driver starts a task as soon as the request that makes it `running` is handled. `run` creates the task at `commands/run.rs:111`, and the follower installs the stop signals only in `follow::drive` (`Signals::install`), reached at `run.rs:158`. A signal in between finds no handler and the default kills the process. The task is left `running`, and the next command recovers it `halted`, rolling back an action in flight, which is what the hangup work of 1b was written to end. The same window exists for every command that starts a task and follows it: `task new`, `task resume`, `approve`, `reject` and `answer`, and in served mode for the client, whose stop signal would then never reach the daemon.
   - **Change:** a command that will follow a task installs its stop signals **before** it sends the request that starts the task. A signal that arrives before the task exists is taken as the first stop signal of the task once it does: the task pauses at its first boundary, as REQ-CLI-005 says, and never runs on unasked.
   - **Test, by state:** a seam (debug builds only, as the others) holds the command between the request and the follower; the signal is sent there; the task ends `paused`, and the process ends by itself, not by the signal. For `run` and for one of the verbs that follow. Run the old test many times on CI too (before: failing at times; after: never).
   - **Mutation:** the signals installed after the request again. Say which test kills it.
2. **`m1_demonstration_asserted` decides by state** (Rosetta, run `46266078066`: `left: "step.finished"`, `right: "task.state_changed"` at `m1_demo.rs:212`). A failure on slow runners is on record, so the test reads an order that timing decides. Make it read the state it means, not the order of two events written close together. Say whether the product's order is what §17.1 promises.

**Then the candidate is the head of `main`.** Say whether anything of the CHANGELOG or the notes changes (nothing should: the defect was never released). The notes beside the request are corrected by the architect in two sentences (Unix's "about five seconds"; Windows's check of the server).

**Return:** `.git-exclude/review-requests/014e-5-before-the-tag/README.md`.

## After review: 014e-6 (before the tag)

The review of 2026-11-30 (`.git-exclude/reviewed/release-0.14.0/README.md`, "014e-5") approved #247 and landed it by fast-forward (`main` = `4ae60f1`).
- **The stop signals now come before the request,** with the seam's tests failing 30 of 30 under the mutation.
- **`m1_demonstration_asserted` decides by state.**
- **The Windows flake of the own-tree test is fixed.**

External design §19.2 now says what a signal does before its task exists, the sentence you proposed. Two things remain before the tag.

1. **LIM-O1 holds while the starting request is in flight** (your open point).
   - **What is wrong:** `run` and `task new` listen before `create_task`, which copies the scope. A signal during a long copy is held until creation returns, so the command does not leave within LIM-O1 (REQ-CLI-005). A second signal is held too, so a user has no way out.
   - **Change** (§19.2):
     - **the first signal while the request is in flight** is said at once, with what it waits for (`the task is being created; it pauses as soon as it exists`), and taken when the task exists;
     - **a second signal while the request is still in flight** ends the command at once, as a second signal always does. Say what is left of a creation ended so (the next command's recovery, or a workspace with no task), and that it is what a killed command always left;
     - the same for the other verbs' requests, which are short.
   - **Test:** with the seam extended to hold the request itself, a first signal says its line and the task pauses when made; a second ends the command within LIM-O1.
2. **`grant` and `revoke` listening early are tested** (the lead's mutation, which survived: `listen_unless_running` always `None`).
   - **The test:** a grant or a revoke of a task that is not running, held by the seam after its request; the signal there; the task ends `paused`, not `running`.
   - **Mutation:** `listen_unless_running` always `None`. Say which test kills it.

**Carried to the release that prepares 1.0, not done here** (your observation): `task.state_changed` is a second write after `step.finished` and the task's state. A crash between them leaves a `completed` task without its event. It is older than 0.14 (since M1), so it is no regression of this release.

**Return:** `.git-exclude/review-requests/014e-6-before-the-tag/README.md`.
