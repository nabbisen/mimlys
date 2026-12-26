# Handoff 020b: one rule for a panic, and the two paths no test shows

**Status (2026-12-26):** open.
**RFC.** 020, decisions 2 and 3.
**Spec.**
- REQ-SEC-011 and REQ-ENG-004, and external design §21: the containment of an adapter's panic, which stays as it is;
- external design §19.5: the daemon;
- the error kinds (`unavailable` with `component`): covered, and unchanged;
- REQ-MDL-010 (the model's change, told once);
- external design §23, M5 (the real rypsok).

**For.** The agent. One draft PR from `main`'s tip. Part 1 stops at a report; Parts 2 and 3 are done in full in the same PR.
**Return.** `.git-exclude/review-requests/020b-the-panic-rule-and-two-paths/README.md`.

**The machine's limit:** the handoffs' common rule, `nice -n 40`, `taskset`, and the thermal guard. Read the temperature in its own command, right before each build.

**Order with 020a-2.** 020b touches other files. Start it when 020a-2's request is returned, or alongside it in its own worktree. Say which.

## Why

The scope of 0.17 found that what a panic in one thread does to the rest is not written down:
- about 100 sites lock a `std` mutex with `expect`, so a poisoned lock panics again;
- about 60 recover the lock with `into_inner`;
- the release build unwinds.

1.0 is the line people stay on longest. **The principle (RFC 020, decision 2): state that a panic may have left half-changed is never used again.** The store is the truth: since 0.16 each transition is one transaction, and recovery at the next start already handles a process that ended at any point.

**What the architect found while writing this, and does not decide yet.** The daemon contains a panic of one request today, on purpose (`crates/mimlys/src/daemon/server.rs:1705-1728`): "a defect in the handling of one request ends that connection, and never the daemon, which owns every client's tasks".
- RFC 020 says that where state may be half-changed, the process ends.
- The two meet at one question: **did the panicking request leave shared state half-changed?** A `std` lock that it held is then poisoned. A request that held none left nothing.
- One reading that keeps both: the containment stays, and a poisoned lock ends the process where today it panics again in every later request.

The reading in Part 1 decides whether that holds. Do not decide it in code.

## Part 1: the reading, before any change to production code

Report each of the following. Stop after it: the architect reviews it, then writes the change as 020b-2, and amends RFC 020 if the reading calls for it.

1. **What a panic does today, on Linux, shown by running it.**
   - Add a test seam, compiled into debug builds only, as `MIMLYS_DEBUG_PANIC_AFTER_CONFIG` is (`crates/mimlys/src/main.rs:243-247`). It makes a chosen place panic, named by the variable's value.
   - Choose at least these places:
     - **(a)** a daemon request's handler, while it holds no shared lock;
     - **(b)** the same handler while it holds a `std` lock that other requests take (name the lock);
     - **(c)** the embedded runtime's task loop, during a step;
     - **(d)** a long-lived thread of the daemon other than a connection's (name it).
   - For each, say:
     - what the client sees: its exit code, its `--json` error kind and `component`, its message, or a hang (bound every run with `run_bounded`);
     - what the daemon does next: whether it goes on running, whether the next request from another client succeeds, fails, panics or hangs;
     - what the log and stderr show;
     - what the next start finds: the task's state after recovery, and the socket or pipe file.
   - Write these as tests that hold today's behaviour, named for what they show. 020b-2 turns them into the rule's tests.
2. **Every lock, classified.** A table with one row for each `Mutex`, `RwLock` and `Condvar` of `std::sync` in the six crates (tests apart). Each row gives:
   - its file and line;
   - what it guards;
   - today's handling of a poisoned lock (`expect`, `unwrap`, `into_inner`, or other);
   - **the class you propose:**
     - **R**, recovered: the guarded data cannot be left half-changed, because it is replaced in one assignment, or is a counter, or a cache that is rebuilt. Say which;
     - **E**, the process ends: anything else.

   A lock of tokio's (which does not poison) is listed apart, with what a panic while holding it leaves.
3. **Every long-lived thread and task:** its name, where it is started, whether a panic in it is caught (`catch_unwind`, a join that reads the panic), ignored (a detached thread), or ends the process.
4. **The containments that stay, by name.** They are covered (an adapter's panic is `unavailable`, with `component` `model_backend` or `tool_provider`) and do not change:
   - `mimlys-core/src/runtime/contain.rs`;
   - `mimlys-exec/src/worker_main.rs:567`;
   - `mimlys/src/follow.rs:2227`;
   - `mimlys/src/daemon/server.rs:1716`.

   For each, say what it catches and what it leaves.
5. **How the process would end, proposed with its trade-offs.** For example:
   - `panic = "abort"` in the release profile, which would also end the containments of item 4 and so is not available as it stands;
   - the hook, which ends the process when the panicking thread is not inside a containment;
   - a single function at each E-class lock, which ends the process with its line.

   For each way, say:
   - what the user sees on stderr and in the log;
   - the exit code;
   - what a client of the daemon gets (RFC 020: the error a daemon's end gives today, never a hang);
   - what the next start does with the socket or pipe file and the task.

## Part 2: `daemon_model_notice` on Windows

- `crates/mimlys/tests/daemon_model_notice.rs` is `#![cfg(unix)]` with no reason given. It uses neither a pseudo-terminal nor a signal.
- **Remove the `cfg`, and make it pass on `windows-latest`.**
  - If a part of it cannot run there, keep the `cfg` on that part only, with the reason written beside it, as the other Unix-only files do (`m5_signals.rs:20`, `stop_at_prompt.rs:13-14`).
  - Do not drop a check to make it pass.
- **The same for `daemon_decision_names.rs`:** it is `#![cfg(unix)]` with no reason written. It uses `common::pty::Terminal`, so write that reason beside the `cfg`, in the others' words.
- **The skip lines on Windows may change.** Explain each change by name. Every other count stays at its baseline.

## Part 3: the real rypsok on CI

- **What:** `m5_real_rypsok` (`crates/mimlys/tests/m5_mcp.rs:2176`) runs on one Linux CI job. It runs against rypsok at the version the book names: `docs/src/reference/external-tools.md:11`, `0.10.0`. Today it runs only when `MIMLYS_RYPSOK_BIN` is set, and no job sets it.
- **The binary:**
  - `cargo install rypsok --locked --version =0.10.0 --root <a directory of the job>`, cached with `actions/cache`, keyed on the version, the runner's OS and the compiler's version;
  - the step's output shows the version that was installed;
  - pin the cache action as the workflow's other uses are pinned (`ci.yml:52`).
- **The run:** a step of its own that runs only that test, with `MIMLYS_RYPSOK_BIN` set. Its output must show that the test ran, not the line `skipped: set MIMLYS_RYPSOK_BIN …`. Make the step fail if that line appears.
- **The test checks what RFC 020 says it checks** (the real server starts, is imported, pinned and called). Today it checks only that the task completed, which a server that never started might also give. Add, from the store or the task's events:
  - the import of `rypsok.web_search`, with its pinned definition's hash recorded;
  - the call reached rypsok: the action's outcome is a result or an error that rypsok returned, not a server start or import failure.

  **Mutation:** `MIMLYS_RYPSOK_BIN` naming a program that is not rypsok (for example `mimlys-testloop`). The test fails. Give its output.
- **The network.** Started with no configuration, rypsok's `web_search` reaches the real Wikipedia (the test's own comment). The test passes either way, but a CI run should reach nothing outside the runner.
  - Read rypsok 0.10.0's configuration. If its search can be pointed at an address on loopback, or switched off so that the call returns rypsok's own error, do that in the test.
  - If it cannot, say so, and the architect decides.
- **If 0.10.0 no longer builds** with the job's compiler, say so, with the error. The test then stays manual (RFC 020); it is not forced.
- **The opt-in tests stay uncounted.** `scripts/check-skip-tier.sh:21-24` names them on purpose. Do not change it.
- **Measured:** the minutes the job gains, cold (no cache) and warm.

## The checks, for the whole PR

- Full CI green, with the skip lines at the baselines, or each change explained by name:
  - not served: 28, 28, 21, 25;
  - skipped tests: 0, 0, 0, 2;
  - other skips: 0, 0, 0, 2;
  - Rosetta 0; minimum Rust version 0.
- `daemon_served`'s `req_cli_005_closing_the_terminal_…` and `req_cli_008_stop_pauses_…` failed once under load in 020a's local run. Run them under load (another build running) five times, and give the counts.
- Clippy on the three targets; `cargo fmt --check`; the repository's check scripts.

## The request

- Part 1's report, item by item, with the tests that show today's behaviour, by name.
- Parts 2 and 3, each with what changed, the tests by name, the mutations and their outputs, and the CI evidence.
- End with the "still open" list: anything not done, and why.
