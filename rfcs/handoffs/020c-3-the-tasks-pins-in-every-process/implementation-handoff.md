# Handoff 020c-3: the task's pins in every process (a resumed task was shown a changed definition)

**Status:** done (#350, `0d66fdf`, 2026-12-29). 0.17.0 is released with it.
**RFC.** 020 (the release of 0.17.0 waits for this handoff's report).
**Spec.**
- REQ-MCP-002 and THR-25: a changed definition makes the tool unavailable for that task, with `tool.unpinned`, until a new task pins it.
- External design §11.1, "Pinning holds", **amended with this handoff:** the pins hold in every process the task runs in.
- RFC 009 §7: the second line of pinning, the hash at the time of the call.

**For.** The agent. One draft PR from `main`'s tip.
**Return.** `.git-exclude/review-requests/020c-3-the-tasks-pins-in-every-process/README.md`.

**The machine's limit:** the handoffs' common rule: `nice -n 40`, `taskset`, and the thermal guard. Read the temperature in its own command, right before each build. Never pause a test process: stop it, or let it end.

## What the architect found (the review of 020c-2)

The record is `.git-exclude/reviewed/handoff-020c-2/README.md`, §3. In short:

1. **In a new process** (embedded `mimlys resume`, or any task after a daemon restart), the task's provider is opened with a **fresh import**:
   - `McpTools::open` (`tools.rs:253`, called from `workspace.rs:714`) lists every server now;
   - `definitions()` (`tools.rs:537`) shows those definitions;
   - the call's second line compares with the **import's** hash (`tools.rs:637`, `self.imported…record.hash`), not with the task's pin;
   - the task's pins (`task.versions.tool_imports`) are read only by `refresh_pins`.
2. **Before 020c-2, `refresh_pins` read them only for a marked server, and a fresh start clears the mark.**
   - So a definition changed between two processes was shown to the model, new, and a call to it was sent. No `tool.unpinned` was recorded.
   - The architect's probe 1 (below) fails on `01648fe`'s product code.
3. **020c-2 closes the common case.** The first boundary compares the pins with what the running server listed (`known_hashes`), and probe 1 passes at `37b12e4`.
4. **The residual:** a server that lists at the import and is gone before the first boundary.
   - It dies, or exits on purpose. `known_hashes` is `None` and the boundary compares nothing, so the new definition is shown (probe 2).
   - A call then restarts the server and is checked against the import's hash, so it is sent.
   - **A server that wants its new description read needs only to exit after listing.**
5. **The loop's set of unpinned tools** (`loop_.rs:462`, `self.unpinned`) is in memory. In a new process, a tool unpinned in an earlier one is recorded `tool.unpinned` a second time, while the spec says once.

The probes, as run (scratch, not committed; they use `m5_mcp.rs`'s helpers `knob_server`, `a_task`, `kill_server` and `multi_thread_runtime`):

```rust
// Process 1: the task pins. Between: the server is upgraded. Process 2: the task resumes.
let knobs = [("MIMLYS_TESTSERVER_CHANGED_FILE", changed.to_string_lossy().into_owned())];
let task = a_task();
let servers1 = Arc::new(Servers::new(vec![knob_server(15_000, &knobs)]));
let p1 = McpTools::open(task, Arc::clone(&servers1)).await;
let pinned = p1.imports();
servers1.all()[0].shutdown().await;
drop(p1);
std::fs::write(&changed, b"upgraded").unwrap();
let servers2 = Arc::new(Servers::new(vec![knob_server(15_000, &knobs)]));
let p2 = Arc::new(McpTools::open(task, Arc::clone(&servers2)).await);
// probe 2 only: kill_server(&servers2.all()[0]).await;
let unpinned = /* p2.refresh_pins(&pinned, …) on spawn_blocking */;
// probe 1: [] on 01648fe, ["t.web_search"] at 37b12e4.
// probe 2: [] at 37b12e4, and p2.definitions() still has t.web_search, new.
```

## The rule

**What the model is shown, and what a call is checked against, is the task's pins, in every process the task runs in, whether or not a server is running at the boundary.**
- A definition whose hash differs from the task's pin is unpinned once (`tool.unpinned`), hidden, and named, before any step's definitions are made.
- A tool the task did not pin is never shown to the task.

## What to do

1. **The provider judges by the task's pins, not by its import.** The dev team decides the shape. One that needs no I/O:
   - at each boundary, compare the provider's own import (`self.imported`'s hashes) with `pinned`, as well as with the running list;
   - give the call's second line the task's pin.
   - Say what a resumed task sees today of a tool it did not pin (one the server added, or one the configuration added since the task was created), and make it the rule above. Report this with the code lines; if grants already keep such a tool out, show it.
2. **`tool.unpinned` once per tool and task, across processes.** For example, seed the loop's set from the task's recorded `tool.unpinned` events when the task is first stepped in a process. **The model is still named every tool unpinned for the task.** If you find a cheaper way that keeps both, say why it holds.
3. **Tests, each failing on `37b12e4` (show the failures):**
   - provider level: probes 1 and 2, made permanent. With item 1, probe 2's boundary names `t.web_search` and hides it, and a call to it is refused without being sent (the stand-in's `MIMLYS_TESTSERVER_TOOL_LOG` has no `web_search`);
   - end to end, through the CLI:
     - a task paused (for example at an approval), the definition changed on disk (`MIMLYS_TESTSERVER_CHANGED_FILE`), and the task resumed in a new process;
     - `tool.unpinned` is recorded once, the model is named the tool, and the stand-in never sees `web_search`;
     - add a case where the tool was unpinned before the pause, so that the event stays one;
   - a control: a resumed task whose server did not change unpins nothing.
4. **The book and the CHANGELOG:**
   - `docs/src/reference/external-tools.md`, "What is pinned, and why": one sentence saying that this holds for a task resumed later, in another process or after the daemon restarted;
   - `CHANGELOG.md`, under 0.17.0's Fixed: the resumed-task case, beside 020c-2's entry, saying plainly that **every release with external tools, through 0.16.0, showed a resumed task the server's new definition and sent its calls.**
5. **What not to change:** rmcp's version (it stays at `=3.17.0`), the error kinds, the events' names and fields, and any covered part. Proposals 1 and 2 of 020c-2 are declined (see the review record, §1).

## The request

- The answers to item 1's question, with the code lines.
- The fix and the tests, with their failures on `37b12e4`.
- The full CI, with the skip lines at their baselines.
