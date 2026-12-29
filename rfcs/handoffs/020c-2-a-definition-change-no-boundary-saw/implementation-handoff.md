# Handoff 020c-2: a definition change that no boundary saw (`m5_pinning_breaks_visibly`)

**Status:** done (#349, `37b12e4`, 2026-12-29). Its review found that a task resumed in a new process was shown a changed definition: handoff 020c-3.
**RFC.** 020 (the release of 0.17.0 waits for this handoff's report). The spec is unchanged unless the report shows that it must change.
**Spec.**
- REQ-MCP-002 and THR-25: a changed definition is unpinned once at the next boundary, named to the model, and hidden. A proposal of it is `unknown_tool`.
- RFC 009 §7: the second line of pinning, the hash at the time of the call.
- External design §21's adapter rules, which are unchanged.

**For.** The agent. One draft PR from `main`'s tip.
**Return.** `.git-exclude/review-requests/020c-2-a-definition-change-no-boundary-saw/README.md`.

**The machine's limit:** the handoffs' common rule: `nice -n 40`, `taskset`, and the thermal guard. Read the temperature in its own command, right before each build. Never pause a test process: stop it, or let it end.

## What happened

- **The run:** CI on the 0.17.0 candidate (#348, head `f2faef0`, run 52313366208, attempt 1), job `minimum Rust version` (Rust 1.97, Linux). **`m5_pinning_breaks_visibly` failed at `crates/mimlys/tests/m5_mcp.rs:837`:** no `tool.unpinned` event at all.
- **The task's events:** `change_definition` succeeded (step 1), then **`web_search` succeeded** (step 2), then `complete` (step 3). So the change was not seen by:
  - the boundary before step 2;
  - the hash check at the time of the call (`tools.rs:622`, `current_hash`);
  - the connection's own check in `ServerHandle::call` (`server.rs`, `DefinitionChanged`);
  - the boundary before step 3.
- **It passed on the re-run** (attempt 2, the same job and commit), so it fails only sometimes. #348 landed as `f2faef0`.
- **The candidate changes no code:** only the version, the CHANGELOG, the book and `RELEASE_RUSTC`. The test passed in every other job of the same run, and in every earlier run on record. It is a race that predates 0.17.0, and may predate 0.16.0.

## What the architect found, and does not decide

1. **rmcp 3.17.0 handles a notification on a task of its own, and a response at once.**
   - `rmcp-3.17.0/src/service.rs:2282` puts `handle_notification` (and so our `on_tool_list_changed`, `client.rs:77`, which sets `dirty`) on `spawn_service_task`, which is `tokio::spawn`.
   - A response is sent to its waiter inline (`service.rs:2290-2298`).
   - **So the test server's order does not decide what the client knows.** It writes `list_changed` before the answer, and its comment (`testserver.rs`, "whoever has the answer has the notice already, whatever the timing") is not true of this client.
   - The product's own comment says that a boundary may look before the notice is recorded (`tools.rs`, near the call's hash check).
2. **But a notice recorded a moment late should still be seen by the next boundary.** In this run the notice was not recorded through two boundaries and two checks. Either the notification task did not run for that long (the job's runner is small, and the test binary runs tests in parallel), or the notice was lost, or something cleared `dirty` without the change reaching the pins.
3. **A path that may never write `tool.unpinned`, to check.**
   - `ServerHandle::list_counted` clears `dirty` whenever it relists, and updates `live.current`, whoever asks: the call's `current_hash`, or a listing for another reason.
   - `refresh_pins` then skips a server that is not `dirty` (`tools.rs:542`).
   - So if the change is first seen by a relist other than the boundary's, the boundary never compares the pins with the new list. `definition_changed` (`tools.rs:492`) inserts into the provider's set, but is `ToolUnpinned` ever appended then?
   - This may be a second defect, or nothing. Read it and say which.

## What to do

1. **Reproduce first.**
   - Run `m5_pinning_breaks_visibly` in a loop under load, for example on one core (`taskset -c 0`), with the other tests of `m5_mcp` beside it, or with an artificial delay of the notification's handling in a test build.
   - Report how often it fails, and on which path.
2. **Find the cause** by the events and the state, not by timing alone. Answer points 2 and 3 above with the code lines.
3. **Decide the fix with the rule in mind:** a changed definition is never used once its change is known.
   - **If the product misses a change it was told of** (point 3, or a notice lost), fix the product. A test must fail on the defect and pass with the fix.
   - **If it is only the order of the client's tasks:**
     - make the test judge by state: wait until the change is recorded (for example `MIMLYS_TESTSERVER_CHANGED_FILE` together with the handle's state through a test seam) before the next step;
     - correct the test server's comment;
     - say in the request whether the product should wait for a notice that has arrived but not yet been handled. **Propose; do not do it in this handoff.**
4. **What not to change:** rmcp's version (it stays at `=3.17.0`), the error kinds, the events' names, and any covered part.

## The request

- The reproduction, with its numbers and commands.
- The cause, with the code lines.
- Points 2 and 3 answered.
- The fix, with a test that fails without it (show the failure).
- The full CI, with the skip lines at their baselines.
