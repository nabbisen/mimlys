# RFC 020 — Current dependencies, and one rule for a panic

**Status.** Implemented in 0.17.0 (released 2026-12-29; handoffs 020a to 020c-3). Accepted 2026-12-26, by the owner (the scope of 0.17, `.git-exclude/reviewed/scope-0.17/README.md`, "Authorized", read as its recommendation, option A of its §3: no 0.17.0; the work below ships as 1.0.0). Amendment 1 (2026-12-27) says how decision 2 applies, after the lead's reading. **Amendment 2 (2026-12-28, the owner): the release is 0.17.0; 1.0.0 only on the owner's explicit confirmation.** **Retitled 2026-12-30:** it was "The road to 1.0". The owner, 2026-12-30: "There is no plan to upgrade to v1 for now. It requires my clear confirmation." Where the text below says 1.0.0, 1.x or 1.1, Amendment 2 says how it reads: the release was 0.17.0, and what waited for "1.1" waits for a later minor release, as its own decision. **Amendment 3 moved to RFC 021** on 2026-12-30, with its handoff, before any work on it began.
**Touches.** The dependencies of the six crates (`Cargo.toml`, `Cargo.lock`); the daemon's and the runtime's handling of a panic in one of their threads (`mimlys`, `mimlys-mcp`, `mimlys-exec`); tests (`daemon_model_notice` on Windows, the real rypsok on CI); external design §13 or §19.5 for the panic rule; the CHANGELOG.
**Release.** **0.17.0** (Amendment 2), through a candidate that is walked; it was 1.0.0, through `1.0.0-rc.1`. **No part that the contract's page covers changes** (0.16.0's promise: "1.0.0 follows with no change to any part that the contract's page covers").

## Summary

A pass that adds nothing to the contract and changes nothing in it. What changes is what keeps the program sound under it:
- current dependencies;
- a written answer to "what does one bug in one thread do to the rest";
- two paths that no test shows working;
- the candidate walked.

## Motivation

The scope of 0.17 checked 0.16.0 as released (`41217b5`) and found:

- **Nine direct dependencies a major version behind:** reqwest 0.12 (no release since 2025-12-22; it carries every request to the model), rusqlite 0.41 (SQLite 3.54.1 bundled), toml 0.8, similar 2, base64 0.22, cap-std 3, jiff 0.2, process-wrap 10 and windows-sys 0.60.
  - RFC 019 Amendment 3 kept them out of 0.16, to keep risk away from the freeze.
  - With all nine moved, the workspace type-checks on Linux, all targets, with one changed line (jiff 1: `mimlys-core/src/clock.rs:54`, `to_zoned`).
  - No new major version raises the Rust floor above mimlys's own (1.97). The highest is rusqlite's, 1.89.
- **Two moves would change something visible, so they are not like the others:**
  - **toml.** 0.8.23 reads TOML 1.0. Every maintained line, 0.9.12 and 1.x included, reads TOML 1.1, so it accepts files that 0.16.0 refuses. The configuration file is a covered part.
  - **reqwest 0.13's `rustls` feature.** It changes the encryption library from ring to aws-lc-rs: C code that every `cargo install` compiles. Today's build has ring and the built-in Mozilla roots (`webpki-roots`).
- **What a panic in one thread does to the rest is not written down.**
  - About 100 sites lock a mutex with `expect`, so a poisoned lock panics again. About 60 recover with `into_inner`.
  - The release build unwinds.
  - The sweep found no path from a task's input to a panic. This is a question to settle, not a defect found.
- **Two paths that no test shows working:**
  - **The notice of a model change, through the daemon, on Windows.** `daemon_model_notice.rs` is `cfg(unix)` with no reason given, and uses neither a pseudo-terminal nor a signal.
  - **A real MCP server since rmcp moved to 3.17 (0.16).** `m5_real_rypsok` runs only when `MIMLYS_RYPSOK_BIN` is set, and no CI job sets it.

## Decision

### 1. The dependencies move, unless a move would change a covered part

- **The rule.** A dependency moves to its current major version unless the move changes what the program accepts, refuses or prints in a part that the contract's page covers. **Such a move waits for 1.1,** where the policy calls it an addition and the CHANGELOG announces it.
- **toml stays on 0.8 for 1.0.**
  - Every maintained line reads TOML 1.1, and the configuration file is covered.
  - The risk of waiting is small: the parser reads the user's own file.
  - toml moves in 1.1, with "the configuration file may use TOML 1.1" under Added.
- **reqwest moves to 0.13 and keeps today's behaviour:**
  - ring;
  - the built-in roots;
  - no proxy for a model's backend (`no_proxy`), and the environment's proxy for a download;
  - no redirect followed to a backend (THR-30).

  If 0.13 cannot keep one of them, the handoff measures what the alternative costs (the build on three platforms, `cargo install`'s time and needs, `deny.toml`'s licenses, the Rust floor) and reports it, and the architect decides at review. Nothing changes silently.
- **similar moves only if the diffs it writes are unchanged, byte for byte,** shown by a test that holds the diff of a known change. Otherwise it waits for 1.1.
- **rusqlite moves.** 0.16.0 must still open a store that the moved build writes. `upgrading.md` says so, as for every release.
- **cap-std and process-wrap sit next to a boundary.** cap-std holds the workspace's directory handles; process-wrap holds the MCP servers' process trees. The lead reads each one's changes between the two majors and reports every change to path resolution, links, handles or the killing of a tree. The hostile corpus and the clause suites run unchanged.
- **One commit per crate,** so that a regression bisects to one crate.
- **The CHANGELOG names the bundled SQLite version.**
- **Not moved:** Wasmtime stays on its long-term-support line (RFC 019 Amendment 3), and rmcp stays at 3.17.0.

### 2. One rule for a panic in a long-lived thread

- **The principle.** State that a panic may have left half-changed is never used again. The store is the truth: since 0.16 each transition is one transaction, and recovery at the next start already handles a process that ended at any point.
- **So:**
  - A lock is recovered (`into_inner`) only where the data it guards cannot be left half-changed (for example, a value replaced in one assignment). A comment beside the lock says so.
  - Everywhere else, a panic ends the process (the daemon, or the embedded command) with the panic hook's line and a line that says the process ended, and what to do: start it again.
  - A client of a daemon that ends this way gets the error that a daemon's end gives today, never a hang.
- **The lead reads first.**
  - Before any change, the lead reports what a panicking request handler does today, embedded and served, on one platform.
  - The rule is written in external design (§19.5 for the daemon, and where the embedded runtime is described).
  - A test makes a request's handler panic inside a daemon. It checks that the daemon ends with its line, that the client is told, and that the next start recovers the task.
  - The test seam is compiled into test builds only, as the other seams are.
- **The rule changes no covered part.** A message's wording is not covered, and the error kinds are those of today.

### 3. The paths no test shows

- **`daemon_model_notice` runs on Windows,** or the reason it cannot is written beside its `cfg`, as the other Unix-only files do.
- **`m5_real_rypsok` runs on CI,** on one Linux job, against the rypsok version that the book names (`reference/external-tools.md`).
  - The binary is built from crates.io at that exact version with `--locked`, and cached.
  - The test passes without a network: it checks that the real server starts, is imported, pinned and called.
  - If that version no longer builds with the job's compiler, the handoff says so, and the test stays manual. It is not forced.
- **The two opt-in tests stay uncounted.** `scripts/check-skip-tier.sh` names them, on purpose. Counting a skip that is permanent by design would leave every job's count above zero forever, which hides a real skip.

### 4. The candidate and the release

- **Before the candidate,** the architect re-reads each decision of this RFC against what was delivered.
- **`1.0.0-rc.1` is walked** as 0.16.0's candidate was: Linux in full with a real model; macOS and Windows read, with CI's model jobs.
- **Then 1.0.0,** after the owner's Go, asked for as for every release.
  - The CHANGELOG's 1.0.0 section says that the contract is 0.16.0's, unchanged.
  - The contract's page says "Frozen at 0.16.0; 1.0.0 is that contract".
  - From 1.0.0 the policy's major, minor and patch apply.

## Compatibility

- **No covered part changes.** Every decision above is held to that, and a move that would change one waits for 1.1 (decision 1).
- **For someone who builds mimlys:** what `cargo install` compiles may change, if decision 1 ends with a different encryption library. The CHANGELOG says so if it does.
- **The store and the configuration keep their versions.** A dependency move that needed a raise would be a major change, and stops at review.

## Phases

1. The architect's documentation commit (the records that §2.2 of the scope found untrue or incomplete), with this RFC.
2. **020a:** the dependencies (decision 1).
3. **020b:** the panic rule and the paths (decisions 2 and 3).
4. **020c:** the architect re-reads, then walks the candidate; then the release (decision 4).

020a goes first: its CI rounds take the longest. 020b touches other files, and is written when 020a is under review.

## Not in this RFC

- **Additions:** adaptive effort, part two; DR-016 and DR-017; LIM-X1 made configurable. These are 1.x minor releases, each with its own RFC.
- **A change of a covered default** (`serve = on_demand`, `run` holding by default): a major change.
- **A second Verus proof:** it needs `mimlys-core` split in two. It fits in 1.x.
- **Wasmtime 60:** due 2027-08, within its first year (RFC 019 Amendment 3).
- **`cargo` in a Windows AppContainer:** no remedy exists.

## Amendment 1 (2026-12-27, the panic rule, after the reading)

**From.** Handoff 020b's Part 1, the lead's reading (review `.git-exclude/reviewed/handoff-020b/README.md`), run on Linux with a debug-only seam (`MIMLYS_DEBUG_PANIC_AT`). It found what decision 2 had not yet met:

- **The daemon contains a panic of one request, on purpose** (`daemon/server.rs`): the connection closes and the daemon goes on serving.
  - A request that held no lock leaves nothing, and the next client is served.
- **A request that panicked while holding the store's lock leaves a daemon that can never write again until it ends.**
  - Every later `run` fails with `internal`, "storage failure: connection_poisoned".
  - The store itself is whole, and a restart works.
- **A panic in a detached task of the daemon ends nothing and says nothing.**
  - The idle watch dies, and the daemon never ends by idleness.
  - The `changes` watcher and the signal listener are the same.
  - Elsewhere, a detached reader's panic leaves its waiter waiting for ever: the worker's stdin reader, `mimlys-stdin`.
- **While probing, a client following a task hung** after a panic in that task's own transaction, even after SIGTERM.
- **Locks:** 111 sites panic again on a poisoned lock (`expect`), 59 use it as it is (`into_inner`), and 23 return an error.
  - Of 61 fields, 56 guard data that cannot be left half-changed: one assignment, a counter, a cache that is rebuilt, one insert or remove.
  - The store's connection is one more such field, because each write is one transaction.
  - Five fields guard several values that move together: the driver's line, the step claims, the unpinned set with its event, the applied container, and the follower's early signals. Three of the five are used as they are today.

**Decision 2, as amended.** The principle stands: state that a panic may have left half-changed is never used again. It is applied in four parts.

1. **The containments stay.** Each one's state is its own:
   - a model backend's or a tool provider's panic (`unavailable`, external design §21's adapters);
   - one execution in the worker (`host_fault`);
   - one daemon request (its connection closes, and the daemon goes on).

   Every place that catches a panic does so through the one containment helper, which marks the thread as inside a containment.
2. **Every lock of `std::sync` is taken through one of two helpers:**
   - **recovered:** for data that cannot be left half-changed, with a comment beside the field that says why;
   - **ending:** a poisoned lock ends the process, even inside a containment.

   **The store's connection is recovered.** A panic inside a write's transaction rolls it back as it unwinds. A recovered connection that still has a transaction open (`is_autocommit()` false) ends the process.
3. **Any other panic ends the process at once.**
   - The panic hook writes its line, then one line that says the process ended after a defect of mimlys, and what to do.
   - A daemon removes its socket first.
   - The exit code is 101, as an uncontained panic gives today.
   - A daemon's client gets the error a lost answer gives (`unavailable`, `component: "daemon"`), never a hang.
   - The next command, or `daemon start`, recovers the tasks (external design §16.3).
4. **A check script holds parts 2 and 3:**
   - no lock is taken in production code except through the two helpers;
   - no panic is caught except through the containment helper.

**Not taken:**
- `panic = "abort"` in the release profile: it would end the containments too.
- The helpers alone: they do not see a panic in a detached task.
- The hook alone: it does not see a poisoned lock under a containment.

**Compatibility.** No covered part changes.
- The exit codes 0, 1 and 2 are covered. 101 is what an uncontained panic already gives.
- The error kinds are today's.
- The wording of the lines is not covered.

The rule is written in external design §20.1, and delivered by handoff 020b-2.

## Amendment 2 (2026-12-28, the release is 0.17.0)

**The owner's decision, 2026-12-28:** "No v1 without my clear confirmation. Use next minor version."

1. **The release of this RFC is 0.17.0, not 1.0.0.** Its candidate is walked before the tag, as 0.16.0's was: Linux in full with a real model, macOS and Windows read with CI's model jobs. It is released after the owner's Go, asked for as for every release. There is no `1.0.0-rc.1`.
2. **1.0.0 is released only on the owner's explicit confirmation of 1.0.0 itself,** asked as its own question. A Go for a release, a scope or a candidate is not that confirmation. Until then, every release is a 0.x minor or patch.
3. **What this RFC promises is unchanged.** 0.17.0 changes no part that the contract's page covers (decision 1 and Compatibility). It is 0.16.0's contract, and so is 1.0.0's when it comes. The CHANGELOG's 0.17.0 section says so, and the contract's page says that 0.17.0 changes nothing it covers.
4. **What this RFC says waits for "1.1"** (toml with TOML 1.1, similar 3, any move that would change a covered part) waits for a release that may change it, as its own decision. That is not 0.17.0.
5. **A defect found before 1.0.0** is fixed in a patch of the latest release: 0.16.x until 0.17.0, then 0.17.x.
6. **The threat register's review** at the candidate is the review for 0.17.0.

## Amendment 3 (2026-12-29; moved to RFC 021 on 2026-12-30)

The documentation work this amendment carried, and its decisions on the audit's findings, are [RFC 021](../accepted/021-the-documentation.md)'s. Its handoff 020d became 021a before any work on it began. None of it was part of 0.17.0.
