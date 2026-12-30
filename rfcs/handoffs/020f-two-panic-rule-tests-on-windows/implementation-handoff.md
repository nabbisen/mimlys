# Handoff 020f: two panic-rule tests without a race on Windows

**Status:** done (#357, `bc4eac4`, 2026-12-31). 0.17.1 is released with it. Opened 2026-12-31. [RFC 020](../../done/020-current-dependencies-and-the-panic-rule.md), decision 2 as its Amendment 1 says; the tests of [020e](../020e-the-follower-test-without-a-race/implementation-handoff.md) and 020b-2. Tests' defects, found on the 0.17.1 release PR's CI. **The program is not changed.** If item 1 or item 3 finds that the program must change, stop and say so in the request.
**Base.** `main` at the commit that carries this handoff.

## What failed

CI run 52865004263 (PR 356, the release commit of 0.17.1, which changes no code), `check (windows-latest)`, `crates/mimlys/tests/daemon_panic_rule.rs`. The same code passed every job on run 52856924184 (`84dfdcc`). The job's re-run (job 163707278612) failed again in (e2), at the same line: the race is frequent on Windows, not rare.

1. **(e2)** `a_panic_in_a_running_tasks_own_transaction_before_the_answer_gives_an_answer_lost_error_and_the_next_start_recovers_it`: every assertion on the client passed (`unavailable`, `answer_lost`, its words, within its bound). It failed at line 579: `hold/create_task` was not there ("the daemon held the answer of create_task").
2. `a_panic_in_the_idle_watch_ends_the_daemon_at_once_with_its_two_lines`, in `wait_until_no_daemon`, through `daemon_pid` (line 161): `daemon status` ended with code 1 and `{"error":{"detail":{"component":"daemon"},"kind":"unavailable","message":"what answered at the daemon's socket did not greet as a mimlys daemon does (end of stream); …"}}`.

## Why, as the architect reads it (confirm it first)

1. **(e2).** `create_task` hands the task to the driver inside `self.control(…)` (`daemon/server.rs`, about line 553). Only after that does `hold_the_answer` write its marker, by a write and a rename (`hold_at`, about line 1211). The driver's first transaction (`store_lock:step_started`) panics, and the panic ends the daemon at once. When the driver is faster than the marker's write and rename (Windows' file system is slow at both), the daemon ends with no marker.
   - **The client's outcome is the same on both orders.** No answer can be written on either: held, or the process gone. The marker's assertion is the only part that depends on which thread is faster.
2. **The idle watch.** `daemon status` looks once (`daemon/command.rs`, `status` through `look_once`). The commands that act look again when a look fails while a daemon ends (`Failing::look_again`, external design §19.5, "A daemon met while it ends"). On Windows a pipe has no file whose removal says that its daemon ended (the comment above `Failing`). So a look that meets the daemon as it closes gets "end of stream", and `status` says so. The test's helper takes any code but 0 as a failure of the test.
   - That helper is older than 020e (020b-2), and it serves every test of the file.

## Items

1. **Read first,** and write it in the request, with lines: what the create path does between handing the task to the driver and the marker (item 1 above), and whether the client can end in any way other than `answer_lost` on either order. If it can hang, or lose the task, stop: that is a defect of the program.
2. **(e2) decides by what holds on both orders.** The request was applied: the task is in the store (`task_ids` has one). No answer reached the client: `answer_lost`. Neither depends on the marker.
   - Remove the marker's two assertions, or keep the first only as "if the marker is there, its `go-` file is not".
   - Say in the test's doc comment that both orders give the same outcome, and why.
   - A new seam that forces one order is not wanted: both orders are the program's, and the outcome is the same.
3. **The helper waits out a daemon that ends.** While it waits for no daemon, `wait_until_no_daemon` (and `daemon_pid` where it serves that wait) takes a `daemon status` that fails with `unavailable`, `component: "daemon"`, as "not ended yet", and looks again within its bound. Any other failure still fails the test.
   - `daemon_pid`'s other callers, which expect a daemon that runs, keep their strict check.
   - **Do not change `daemon status`.** Whether it should look again as the acting commands do is a question, not this handoff's work. Write in the request what you find: does external design §19.5 name `status`'s single look; and is "end of stream" all a user sees in that window? The architect decides from that.
4. **Show it.**
   - A mutation for item 2: delay the marker's write in `hold_at` by a test-only sleep, so that the driver is always faster. The old assertion then fails every time, and the new test passes.
   - A mutation for item 3: make the helper strict again; say whether a Linux run can show the failure at all, and do not force it if it cannot.
   - Run (e2) and the idle-watch test 100 times each locally (by the thermal rule), and say how many passed.

## Checks

`cargo test -p mimlys --features test-bins --test daemon_panic_rule`, on Linux. CI for macOS and Windows: re-run `check (windows-latest)` up to three times on the head, and give each run's result. The skip baselines are unchanged.

## What to return

`.git-exclude/review-requests/020f-two-panic-rule-tests-on-windows/README.md`: item 1's reading, with lines; the changed tests; item 3's answer on `daemon status`; the mutations; the local runs; CI on the head.
