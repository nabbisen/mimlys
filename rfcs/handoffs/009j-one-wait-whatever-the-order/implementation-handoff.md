# Handoff 009j — One wait whatever the order, and a redaction test that matched an id (between 018a-5 and 018b)

**Status (2026-12-01): done.** Landed at `914398d` (`.git-exclude/reviewed/handoff-009j/README.md`).

**RFC.** [RFC 009](../../done/009-mcp-client-and-tool-pinning.md), the pinning rules; handoff 009h item 7, which this one makes whole. **From.** Two first-time failures on `main`, after 018a-4 landed; neither is in code that 018a touched.

**Specification** (amended before this handoff): the external design's rule "An unanswering server costs one wait in a step", beside "Pinning holds".

**Embargo:** none.

## Today

These are as found on `main` at `3b9cb8e`.

### Failure 1: run 46607853131, macOS x86_64 under Rosetta

- **The failing test:** `m5_mcp::req_mcp_007_an_unanswering_server_costs_one_wait_in_a_step`. It panicked at `m5_mcp.rs:3642`: `the action waited 1003 ms for a server the boundary found unanswering`. **1003 ms is the server's whole deadline (1 s), not a slow machine.**
- **What the code does:**
  - `McpTools::refresh_pins` (`mimlys-mcp/src/tools.rs:532`) relists only a server that `is_dirty()`, and records a failed relisting in `boundary_failures`.
  - `execute` (`:603`) answers from `boundary_failures` without asking again.
  - **But a call's own pin check that fails** (`current_hash` → `list_for`, `:620-642`) **is not recorded:** `map_server_error` returns, and `Server::list_counted` leaves the list marked stale (`dirty`) for the next asker.
- **The cause, by reading; confirm it:**
  - `dirty` is set by the connection's notification handler when `list_changed` arrives, and rmcp runs that handler on a task of its own. So the notification of step 1's `change_definition` can arrive **after** step 2's boundary has looked at `is_dirty()`.
  - Then the boundary does not relist, and the call's pin check waits out the second itself.
  - Any retry of the action in that step (LIM-T3) finds `dirty` again and waits a second time: two waits in a step, which is what 009h item 7 was for.
- **The test's assertion** (`wall < 500` for every search) assumed the boundary saw the notification.

### Failure 2: run 46607721986, macos-latest

- **The failing test:** `m5_mcp::req_ctx_007_a_secret_a_server_echoes_is_redacted_in_the_cause_the_keys_and_the_cut`. It panicked at `m5_mcp.rs:520`: `observations holds 5b4a`.
- **The record it showed holds no secret:**
  - **its `observation_id` is `01a230c8-c821-74ea-973d-55b4a785bafe`,** which contains `5b4a`;
  - **the test looks for the fragments `tok-` and `5b4a`** of its secret (`tok-9f8e7d6c5b4a`) **in the whole record,** ids included;
  - **a random UUID contains any given four hex digits** often enough to fail now and then.
- **A test defect, not a leak.**

## Items

1. **A call's own failed pin check is remembered as a boundary's is** (the specification's rule).
   - **What changes:** when `execute`'s pin check fails with a server error that is not the first stop request, record the server and the reason in `boundary_failures` before returning, so that every later call to that server in this step, a retry included, answers at once.
   - **What does not change:** `refresh_pins` still clears the record at the next boundary.
   - **Before you change it, confirm the cause** with a test that forces the order. For example, a test server that sends `list_changed` only after a delay longer than the boundary takes. Show the second wait without the fix, and one wait with it.
   - **If the cause is another,** say so in the request before you build a fix.
2. **The test of failure 1 asserts the rule, not the order.** **At most one action of the step waits about the deadline; every other ends at once** (well under the deadline). Keep the boundary's case (the notification arrived first) as it is, and add the case of item 1's forced order.
3. **The redaction test looks for the secret's fragments only where text from the server can be:**
   - the `payload`, the `cause` and the keys, which is what its name says;
   - **or** with fragments that cannot occur in an id (for example, a secret whose tail is not hexadecimal: `tok-9f8e7d6c-zq`).

   **Either way it must still fail if the secret, or the cut answer's tail, leaks into any field.** Show that with a mutation.

## Tests and mutations

- **Item 1:**
  - the forced-order test: a call and its retry, at most one wait;
  - **mutation:** the new record left out. The forced-order test must fail.
- **Item 3:**
  - **mutation:** the redaction of the cut answer's tail turned off. The test must fail.
  - **The test must not fail on an id:** run it 200 times in a loop, at `nice -n 40` on your cores, with the thermal rule, before and after, and give the counts. The failure is rare, so say how many runs, not "it passes".

## Book and CHANGELOG

The CHANGELOG's Unreleased "Fixed" entry: an MCP server that does not answer its listing could cost a task two waits in one step when its change notice arrived late.

## Return

- **The review request** at `.git-exclude/review-requests/009j-one-wait-whatever-the-order/README.md`.
- **What it holds:**
  - the cause as confirmed;
  - the tests;
  - the mutations' results;
  - the loop's counts;
  - CI's run with every skip counted against its baseline. **The baseline of tests not run through the daemon is 26, 26, 19 and 23.**
