# Handoff 022d: four costs measured, for the owner to decide

**Status.** Open (2026-12-31). [RFC 022](../../accepted/022-the-program-held-to-its-decisions.md) decision 16.
**Base.** `main` at the commit that carries this handoff.
**Measurement only.** Nothing in the program changes here. Each result goes to the architect, who brings the options and their costs to the owner. Write no code on `main` beyond what a measurement needs, and keep that in the request, not in a commit for landing.

## How to measure

Real projects of three sizes, named in the request:
- a small Rust crate;
- a Node project with `node_modules`;
- a large repository of your choice, with build outputs present.

For each item give times (median of five runs, on a named machine), bytes stored, and what changes for the user. Use the release build. Mind the machine's temperature, as for every long run.

## Items

1. **Snapshot coverage** (RFC 006 decision 1: "excluded paths never appear" in snapshots).
   - Today the snapshot's walks take no exclusion (`crates/mimlys/src/workspace/snapshot.rs:513, 640, 924`), so what LIM-W4 and LIM-W5 exclude is hashed and stored before and after every write, build outputs included.
   - **Measure:** the time and bytes of a snapshot with and without the exclusions, on each project; and the growth of the store over a task of twenty writes.
   - **Say what a rollback would then no longer undo:** a change the model made under `target/` or `node_modules/`, or to a secret-pattern file it was never shown.
2. **Confining an MCP server.**
   - A server is started with a cleared environment, its own session (a Job Object on Windows) and the data directory as its working directory (`crates/mimlys-mcp/src/client.rs:228-249`, `crates/mimlys/src/config.rs:447`). Nothing else limits it. RFC 014 accepted it as an unconfined program.
   - **Measure, per platform,** what running it under the host tool's confinement would take:
     - the clauses that apply;
     - the read and write sets a server such as rypsok needs (its own files, its cache);
     - its network, by domain where the platform can;
     - the start-up time added;
     - what breaks for a server that expects more.

     Run the real rypsok, as CI does.
   - **Say also** whether its working directory can be a directory of its own rather than the data directory, and what that costs.
3. **A snapshot around the dependency step.**
   - Its effect is `external_read` (`crates/mimlys-core/src/host_tool.rs:33`, `:264`), so no snapshot is taken before it (`crates/mimlys-core/src/runtime/loop_.rs:2343`). It can write the workspace: `npm ci` fills `node_modules`; `cargo fetch` may write `Cargo.lock`.
   - P6 says every write action has a snapshot before it.
   - **Measure:** the time and bytes of a snapshot taken before the step and after it, on the Node project and the Rust crate, with item 1's exclusions and without.
   - **Say** what a failed step leaves today, and what a rollback would restore.
4. **Cloning on macOS and Windows** (RFC 022 decision 12).
   - **Measure the time** of making a workspace with the current copy, and with each of:
     - `std::fs::copy`, which uses `fclonefileat` on macOS;
     - `clonefile`;
     - Windows' block clone (`FSCTL_DUPLICATE_EXTENTS_TO_FILE`) on ReFS or a Dev Drive.
   - **Say** what each does with:
     - permissions and the executable bit;
     - a file the copy cannot clone;
     - errors part way.

     The copy must stay a copy: a later change to the project must never reach the workspace, nor the other way round.

## What to return

`.git-exclude/review-requests/022d-four-costs-measured/README.md`, one section per item:
- what was measured;
- on what machine and projects;
- the numbers;
- what changes for the user;
- what you would recommend, and why.

The architect brings it to the owner; no decision is taken in the request.
