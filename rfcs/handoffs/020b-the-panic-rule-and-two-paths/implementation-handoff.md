# Handoff 020b: one rule for a panic, and the two paths no test shows

**Status (2026-12-28):** done. Parts 1 to 3 landed (#344, `3f1e5bc`); 020b-2 landed (#345, `f6f5b50`); 020b-3 landed (#346, `2f9e080`); 020b-4 landed (#347, `9bb8d38`).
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

## After review: 020b-2 (the panic rule, delivered)

The review of 2026-12-27 (`.git-exclude/reviewed/handoff-020b/README.md`) found #344 sound. The rule is decided:
- **RFC 020 Amendment 1;**
- **external design §20.1**, which is the specification here. Read it first.

The four tests of `daemon_panic_today.rs` hold today's behaviour. This handoff turns them into the rule's tests.

0. **The order.** #343 (020a-2) and #344 both start at `64b464c`. The one the architect lands first is on `main`. **Rebase the other on `main`'s tip and push it.** Once its CI is green the architect lands it, and re-runs any macOS job that got no runner. Then open 020b-2's PR from `main`'s tip.
1. **The two lock helpers and the containment helper.**
   - **Recovered:** takes a `std` lock and, if it is poisoned, clears the poison and returns the guard.
   - **Ending:** takes a `std` lock and, if it is poisoned, ends the process as §20.1's last row says. It does so **even inside a containment.** A panic would be caught there, so the helper must end the process another way. Say how, and show it.
   - **The `Condvar` waits** follow their lock's helper.
   - **Containment:** the one way a panic is caught. It marks the thread as inside a containment: what `panic_text::inside_containment` reads, and what `runtime/contain.rs` does today. `worker_main.rs:567`, `daemon/server.rs:1716` and `download.rs:197` use it. Report what `client.rs:471` (`resume_unwind` of the embedded driver) becomes once the driver's panic ends the process at once: removed, or kept with its reason.
   - **Every field of your table** (`evidence/31-part1-item2-locks.md`) is taken through its class's helper. Each recovered field has a comment saying why its data cannot be left half-changed, in your table's words.
   - The five fields of the ending class: `line`, `slots`, `unpinned`, `container`, `early`.
   - **The store's connection** is recovered. After recovery, `is_autocommit()` false ends the process. Today's `connection_poisoned` error goes; say what replaces each of its 23 sites.
   - Where the helpers live, which crate depends on which, and `scripts/check-core-deps.sh` still passing: say so.
2. **The hook ends the process** when the panicking thread is not inside a containment (`mimlys-exec/src/panic_hook.rs`, the binaries `mimlys` and `mimlys-worker`).
   - **The second line,** after the panic's own line, says that mimlys ended after a defect of mimlys, and what to do. Embedded: the next command recovers the tasks; `mimlys task list` shows them. A daemon: `mimlys daemon start`, or any command. Read the words against §20.1. They are not covered, but they must be true.
   - **A daemon removes its socket before it ends.** On Windows the pipe goes with the process: say so. In its log, the panic's line and the second line.
   - **Exit code 101.**
   - **Show that ending from inside the hook cannot hang** on a lock another thread holds (stderr, stdout, the log's writer). If `std::process::exit` can, say what you use instead and why. `unsafe` stays forbidden.
   - **The worker:** a panic outside an execution's containment ends the worker, and the host already reads that as `host_fault{worker_died}` and restarts it (§20). Say that this holds.
3. **The tests,** in `daemon_panic_rule.rs`, which replaces `daemon_panic_today.rs`. A file name that starts with `daemon_` keeps the served run away from it.
   - **On the three platforms,** unless a part cannot run on one. Then the reason goes beside its `cfg`, as in the other files. Every run is bounded with `run_bounded`.
   - **(a) A request that panics holding no lock:**
     - its client gets an error (name it), never a hang;
     - the daemon goes on, with the same process id;
     - another client's `run` completes.
   - **(b) A panic inside a write's transaction.** Add a seam place inside the body, after a first statement has written:
     - the daemon goes on;
     - what the statement wrote is not in the store;
     - `integrity_check` is ok;
     - another client's `run` completes.
   - **(b2) A request that panics while holding a lock of the ending class.** Add a seam place in one of them, and say which:
     - the daemon ends at that lock's next use, with its two lines in the log, and its socket is gone;
     - a waiting client gets `unavailable`, `component: "daemon"`;
     - the next `daemon start` recovers.
   - **(c) The embedded step:**
     - exit 101 and the two lines on stderr;
     - the next command halts the task with `recovered`.
   - **(d) The daemon's idle watch:**
     - the daemon ends at once, with its two lines in the log, and its socket is gone;
     - the next command says that no daemon runs, as for a daemon that ended.
   - **(e) The hang met while probing.** A panic in a running task's own transaction, while a client follows the task (`store_lock#N` on a later transaction):
     - the following client ends with `unavailable`, `component: "daemon"`, within its bound;
     - the next start recovers the task.

     If (e) is the same path as (b) once the connection is recovered, say so, and show what the follower sees.
   - **(f) The abort of the served run** ("panic in a destructor during cleanup … aborting"):
     - reproduce it on `main` before the change, and name the destructor;
     - show that the rule removes it.
   - **Mutations,** each with the test that kills it and its output:
     - the recovered helper ending instead;
     - the ending helper recovering instead;
     - the hook not ending;
     - the daemon not removing its socket;
     - the connection's `is_autocommit()` check removed;
     - one ending-class field moved to the recovered helper.
4. **The check script** (`scripts/check-panic-rule.sh`, or a name you give it, run by the rules job). In production code (a file before its `#[cfg(test)]`, the test files apart) it refuses:
   - a `.lock()`, `.read()`, `.write()` or `.wait(` on a `std::sync` type that does not go through the helpers;
   - a `catch_unwind` outside the containment helper.

   **Fixtures it must refuse,** each with its verdict, as the other check scripts do. A row on `repository-guards.md`.
5. **The book and the records.**
   - **The book:** if the page of errors or of the daemon says what happens when mimlys "crashes", read it against §20.1 and say what changed. The architect has written §20.1 and Amendment 1.
   - **The CHANGELOG,** under `[Unreleased]` → "Changed": one line saying what a panic does now. It is behaviour that is not covered, but a user may meet it.
6. **The rypsok step's minutes when its cache is warm,** from this PR's runs.

**For the whole PR:**
- Clippy on the three targets; `cargo fmt --check`; the check scripts.
- Full CI, with the skip lines at the baselines, or each change explained by name.
- **The thermal rule** (the review's note). A run under load uses a load that keeps the machine under 85 °C. Stop starting new runs once a reading reaches it.

**Return:** `.git-exclude/review-requests/020b-2-the-panic-rule/README.md`. Its commit table is checked against `git log`.

## After review: 020b-3 (the rule's last gaps)

**Status:** done (#346, `2f9e080`, 2026-12-28).

**Why.** The panic rule holds on every platform. What is left are four gaps: two where the record says more than the code holds, two that a future change could slip through. Each is small. Close them before 1.0, so that the rule's claims are true as written.

**Start from `main`'s tip.** One PR.

1. **Every lock field says its class, and the check script holds it.**
   - 16 production lock fields have no `Lock: recovered|ending. <why>` line:
     - `client.rs:209` `next`;
     - `follow.rs:239` `prompt`;
     - `daemon/server.rs:102` `seen`, `:105` `stopped`, `:114` `cut_answer`;
     - `mimlys-model/src/openai.rs:204-207` `transport`, `last_usage`, `last_text_chars`, `context_recheck`;
     - `mimlys-mcp/src/server.rs:270` `last_start_failure`, `:272` `events`;
     - `mimlys-exec/src/worker.rs:235` `probe_cache`, `:238` `require`, `:250` `restarts`, `:251` `facts`;
     - `mimlys-core/src/driver.rs:80` `failures`.
   - Their helper is already right: each is `recovered()`, and the architect read every use. Write the comment for each, saying in the table's words why its data cannot be left half-changed.
   - **`stopped` needs the most care.** `stop()` holds it across the whole stop. A contained panic in the middle leaves `None`, and the next `stop` runs the stop again. Say why running it again is whole, or change the class if it is not.
   - **Make the script hold it.** In production code, refuse a field whose type names `Mutex<` or `RwLock<` and has no `Lock: recovered.` or `Lock: ending.` line in its doc comment. A comment above a group of fields does not count: one line per field. Add fixtures for a field with the line, one without it, and a field in test code, plus a mutant that removes the check.
   - Regenerate `locks-by-field` for the request; it should list 65 fields.
2. **A panic in the payload's destructor is contained, as the comment says.**
   - Today `guard::contain` drops the thread's mark before `Panicked::from_payload` drops the payload. A panic hook runs before unwinding begins, so the binaries' hook finds the thread unmarked and ends the process with 101. The architect reproduced that order in a standalone program.
   - The unit test `a_panic_in_the_payloads_drop_is_stopped_too` passes only because no ending hook is installed in it.
   - **Fix:** take the payload's text and drop the payload while the thread is still marked.
   - **Test:** a child process with the binaries' hook installed (as `panic_hook/tests.rs` does), where `contain(|| panic_any(<a type whose Drop panics>))` returns `Err` and the process goes on. It fails on today's order: show that.
3. **The check script refuses the other ways a `std` lock's poison is met:** `Mutex::try_lock` (`TryLockError::Poisoned`), `Mutex::get_mut` and `Mutex::into_inner`.
   - There is no instance today.
   - `std::fs::File::try_lock` and `try_lock_shared` are used in `registry.rs` and `reader.rs`, and they must still pass.
   - `.get_mut()` and `.into_inner()` are common on other types. Choose what the script can hold without a type checker, for example `sync::TryLockError` and `TryLockError::Poisoned` refused, and `Mutex::get_mut`/`Mutex::into_inner` in a path refused. Say what it still cannot see.
   - Fixtures for each verdict, plus a mutant per new check.
4. **`daemon_served`'s two tests get a sleeper length each.** They share `1239` today, and in your run one cause failed both. Name each length after its test, or give a reason not to.

**How to run (both from 020b-2's review):**
- **The thermal rule.** Read the temperature in a command of its own, right before each run. Start only under 85 °C; at 85 °C or more, wait for 80 °C before starting. **Never pause or stop a test process that has started.** A watcher that pauses the process group breaks this rule: a paused run measures the pause. Add no load of your own.
- **Start test runs with `setsid`, not `nohup`.** `nohup` makes the shell ignore SIGHUP, and the tests' own clients inherit that.

**For the whole PR:**
- Clippy on the three targets; `cargo fmt --check`; the check scripts, with `test-check-panic-rule.sh` and `--mutants`.
- Full CI, with the skip lines at the baselines.

**Return:** `.git-exclude/review-requests/020b-3-the-rules-last-gaps/README.md`. Its commit table is checked against `git log`.

## After review: 020b-4 (the ending's two lines, written whole)

**Status:** done (#347, `9bb8d38`, 2026-12-28).

**Why.** `main`'s CI on `d2f8c3e` (run 52217282395, `check (windows-latest)`) failed in `daemon_panic_rule`'s test `a_panic_in_the_idle_watch_ends_the_daemon_at_once_with_its_two_lines`, at `daemon_panic_rule.rs:245`. The second line of the log did not parse: `Error("trailing characters", line: 1, column: 270)`. Column 270 is about the length of the daemon's second line, so something was appended after it before its newline.

- **The cause, from the code.** `end_after_a_defect_removes` (`daemon/server.rs`) writes each line with `writeln!(file, "{line}")` on an unbuffered `File`. That is two writes per line: the text, then `\n`.
- The daemon's own log writer writes each of its lines whole, in one write through its own lock (`logging.rs`, `RedactingFile::flush`).
- So a log line that another thread of the daemon writes at the same moment can land **inside** the second line (before its newline) or **between** the two lines.
- The test then fails, and a reader of the log meets a line that is two JSON objects.
- It is a race. It passed on Windows in #345's and #346's runs. It can happen on every platform: `O_APPEND` keeps each write whole, not a pair of writes.

**Start from `main`'s tip.** One PR.

1. **The two lines go to the log in one write.** Build one buffer that holds both lines, each with its newline (`"{first}\n{second}\n"`), and write it with one `write_all`. Keep the rest of the step as it is: its own file handle, no lock of the daemon's, the socket removed first.
2. **A test that holds it, without a race.**
   - Make the step's write a function over `impl Write`.
   - Unit-test it with a writer that records each call to `write`: exactly one call, holding both lines with their newlines.
   - Mutation: one `writeln!` per line. Show it fails.
3. **The daemon test says what it saw.** In `assert_two_lines`, a line that does not parse fails with the line and the log's text, not a bare `unwrap`.
4. **Look for the same pattern** wherever the ending writes: the standard error step writes under `stderr().lock()`, which other writers of the process also take. Say whether anything else writes a line in more than one call to a file that another writer appends to. Fix it the same way, or say why not.

**For the whole PR:**
- Clippy on the three targets; `cargo fmt --check`; the check scripts.
- `daemon_panic_rule` run several times on Linux.
- Full CI, with the skip lines at the baselines.
- The thermal rule, and `setsid` for test runs, as in 020b-3.

**Return:** `.git-exclude/review-requests/020b-4-the-ending-lines-written-whole/README.md`. Its commit table is checked against `git log`.
