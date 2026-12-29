# RFC 020 — The road to 1.0

**Status.** Accepted 2026-12-26, by the owner (the scope of 0.17, `.git-exclude/reviewed/scope-0.17/README.md`, "Authorized", read as its recommendation, option A of its §3: no 0.17.0; the work below ships as 1.0.0). Amendment 1 (2026-12-27) says how decision 2 applies, after the lead's reading. **Amendment 2 (2026-12-28, the owner): the release is 0.17.0; 1.0.0 only on the owner's explicit confirmation.** **Complete: 0.17.0 was released on 2026-12-29** (handoffs 020a to 020c-3). **Amendment 3 (2026-12-29, the owner's request): the book made true to the program**, handoffs 020d and 020e, documentation only.
**Touches.** The dependencies of the six crates (`Cargo.toml`, `Cargo.lock`); the daemon's and the runtime's handling of a panic in one of their threads (`mimlys`, `mimlys-mcp`, `mimlys-exec`); tests (`daemon_model_notice` on Windows, the real rypsok on CI); external design §13 or §19.5 for the panic rule; the CHANGELOG.
**Release.** **0.17.0** (Amendment 2), through a candidate that is walked; it was 1.0.0, through `1.0.0-rc.1`. **No part that the contract's page covers changes** (0.16.0's promise: "1.0.0 follows with no change to any part that the contract's page covers").

## Summary

The last pass before the promise of 1.0. Nothing is added to the contract and nothing in it changes. What changes is what a long-lived 1.x needs under it:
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

## Amendment 3 (2026-12-29, the book made true to the program)

**The owner's request, 2026-12-29:** refinement and housekeeping of the documentation. The dev team's audit of every page against the code of 0.17.0 found 275 findings (121 certain, 116 probable, 38 unsure). The lead checked the strongest of them against the code: they hold. What a long-lived 1.x needs under its contract includes a book that says what the program does. This amendment carries that work.

1. **Two handoffs, documentation only.** **020d, the book true to the program:** every statement the code contradicts, stale or missing, in every page of the book and in the root files. It also clears the work-process words out of the pages for users. **020e, the pages readable:** long paragraphs and table cells, and change history inside the maintainers' normative text. It is written when 020d is under review. Neither changes what the program does. **The code at 0.17.0 is the truth.** Where a page and the code differ, the page changes. If the code looks wrong instead, the work stops and says so. It does not change the code.
2. **No release is decided here.** The book's root is the latest release's book (external design §22.2), so the changes reach it with the next release, and `/dev/` shows them at once. Whether a 0.17.1 carries them sooner is asked when 020d lands, with its cost.
3. **One status line for the living pages.** "Baseline 1.0 (2026-10-02)" reads as a release that does not exist. Every page that carries it, and repository guards' "Status: 2026-11-03", says instead: "**Status:** a living document: it describes the latest release; what changed when is in the CHANGELOG. First baseline 2026-10-02." **"v1" and "in v1" go.** Each sentence that used them says what holds now (for example: "mimlys exposes no MCP server").
4. **The pages for users carry no work-process words.** These are the pages outside `maintainers/`, and `README.md`, `CONTRIBUTING.md` and `SECURITY.md`. They name no handoff, review, milestone label (M3, M4 …), run label ("run B", "S2"), audit id, "the owner" or "the architect". Each is replaced by what it means. A link to a report stays, as a link. A limit's id is not used bare: the page gives the value in words. The id may follow, linked to the register. A message that prints the id (`LIM-X1`) is quoted as printed. **History in those pages** ("from 0.10", "before 0.12", "today", "Upgrading from 0.10: read this") moves to the upgrading page, or goes where the upgrading page already says it. It stays only where a reader holding an older store or file needs it to act. CONTRIBUTING says once who "the architect" is: the maintainer who reviews and lands changes. The maintainers' pages are 020e's, except where a handoff stands for a release ("from 014d"): that becomes the release ("from 0.14") in 020d.
5. **No tracked page of the book, and no root file, cites a path a clone does not have** (`.git-exclude/…`, "the owner's archive"). The RFCs and handoffs are records of the work and stay as written.
6. **One home per fact.** Uninstalling is `uninstalling.md`: host tools' "Removing mimlys" links to it. Going back to an older release is `upgrading.md`: storage's section links to it. The contract's page stays a reader's copy of external design §22.6, by its own words.
7. **Decisions on the findings that needed one:**
   - **What writes to your project** (A-5, B-7). The pages say: two commands write to your project, `promote` and `rollback --promotion` (which puts back what a promotion replaced), and each asks first. A host tool writes only the paths a `host_write` grant names. "The only command" goes.
   - **Where the registry is** (A-6, B-16, C-13). One rule, stated in the storage page's table as a `run/` row, and linked from the other pages: `$XDG_RUNTIME_DIR/mimlys` on Linux when that variable is set; otherwise `run/` under the platform's default data directory. It is inside the data directory only when the default data directory is used.
   - **The model named in the first-contact pages** (A-4). The 7B stays the one measured on whole tasks, and the commands keep its file names. The pages add that CI runs this first hour on every change with Qwen3-4B-Instruct-2507 at Q6_K (3.3 GB).
   - **INV-14** (H2-17) reads: "Secrets never appear in prompts, observations or logs, nor in the environment of the worker or of a tool; an MCP server receives in its environment only the secrets its own `env_secrets` declares." This is what REQ-PRIV-003 and the code already do.
   - **REQ-SCHED-001** (G-4) says what is built: at most LIM-X1 tasks run per runtime and at most LIM-X2 executions are in flight. Without a daemon, a command that would run a second task is refused `conflict`, naming the holder. Under a daemon, the task waits in line (`task.line_changed`; `queued behind task <id>`), in the state it had. Nothing is dropped. Its two sentences on a stalled task and on a decision stay. The "Not met through 0.9 …" note goes. REQ-CLI-007's "reasons a task is queued" is read the same way.
   - **REQ-MCP-002** (G-11) gains 0.17's rule (external design §11.1): the pins hold in every process the task runs in; a call is checked against the task's pin; `tool.unpinned` is written once per tool and task.
   - **REQ-SEC-011 and REQ-ENG-004** (G-10) follow §20.1, which they cite: what is contained; the store's write rolled back as the panic unwinds; any other panic ends the process.
   - **Exit codes** (D-2, F-9, H2-16). The covered codes stay 0, 1 and 2. Where a page lists them, it adds that a defect of mimlys's own ends with 101, which is not covered. §20.1 adds the one exception its hook has: an ending held up for five seconds is aborted, so the process ends by `SIGABRT` instead. The "defect of its own" section of the troubleshooting page shows the two lines as the JSON they are (B-24).
   - **The limits register's "Range"** (F-14) is defined again. For a row with a configuration key, it is what the key admits. For a row without one, marked "no key", it is the bound within which a later release may move the default: not a setting.
   - **LIM-E4's basis** (I-8). The longest completed run of the M4 task was 11 steps on llama-server and 16 on Ollama (the M4 report's run B). 22 holds both, and the value does not change. The register, the configuration page and the M8 report say so, without "at most 11" or "any 7B run".
   - **REQ-PLAT-001's reason** (G-12). 1.97 is the floor the project builds and tests (the `msrv` job). The dependencies need 1.95 (Wasmtime 48). The floor does not move.
   - **The unused id between REQ-TASK-013 and REQ-TASK-015** (G-5) stays unused. The page says so in one line after REQ-TASK-013 (reserved for a self-review that was never accepted), and it does not write the id in full: `check-doc-refs.sh` refuses an id that is cited but not defined.
   - **REQ-ENG-008** (G-6, F-30) is met structurally, by the book's workflow and its tests under `scripts/book/`, and `scripts/req-test-map.txt` says so. The check then names no requirement.
   - **The milestone reports** (I-1 to I-28) are dated records, and they stay records. Each begins with one line: what was measured, when, on which release or commit; that it is not kept up to date; and where today's behaviour is written. A short index page lists them under "Reports". Their text is not rewritten, with two exceptions. A figure or date that is wrong, or that the same report contradicts, is corrected (I-5, I-8, I-14, I-22, I-25). A passage a later section overrules (I-13, I-16, the pre-0.11 sweeper of I-18) is marked "superseded, see …" where it stands.
   - **ROADMAP** (F-41 to F-47) says where the project stands now. It gets a short status line (0.17.0 released; 1.0.0 only on the owner's confirmation), the releases as a list, and the milestone principle as it is (a milestone was one release, until 0.16). Its RFC table lists every RFC, in order, with its folder's status. A delivered plan is written as delivered, and a superseded "Next" is replaced by what happened.
   - **CHANGELOG** (F-48, C-4). The version headings get their link definitions (each to its GitHub release), and the garbled "a record of its holds a word" is mended. No released entry changes otherwise.
8. **Code is touched only where its text is wrong:** `model probe`'s help ("the first two", D-5), and the comments of F-22 and H1-16. Nothing a test or a user relies on changes. CI holds the rest as it holds the program: the doc checks, the tested blocks of every page, `check-req-tests.sh`.
