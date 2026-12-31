# Handoff 022c: the platforms held to their decisions

**Status.** Open (2026-12-31). [RFC 022](../../accepted/022-the-program-held-to-its-decisions.md) decisions 12 to 15.
**Base.** `main` at the commit that carries this handoff.
**Needs** a Linux kernel below 6.12 (item 4) and a Windows machine (item 2). A CI runner is enough for both, if you can show its kernel and its `mimlys status`.

## The rule of this handoff

Read the code at the lines given first. Line numbers are those of `0.17.1`.
- Items 3 and 4 were found by reading, not by running. Show first that they happen. If one does not, stop on it and report what you saw.
- No part the contract covers changes. A `status` value that was false becomes true.

## Items

1. **`status` says block sharing only where the copy uses it** (decision 12; P10, CLR-1).
   - A task's working copy is made with `std::io::copy` (`crates/mimlys/src/workspace.rs:427`). Its comment (`:416`) promises "a reflink on a filesystem that has them". The standard library hands that copy to the kernel only on Linux and Android, so on macOS and Windows every workspace is a full copy.
   - `status --storage` reports `reflink: yes` for APFS and ReFS (`crates/mimlys/src/storage.rs:46-48`), and `reference/storage.md:111-134` says those copies take no extra space.
   - `status` reports what the copy does on the platform it runs on:
     - Linux: as today;
     - macOS and Windows: no sharing, whatever the filesystem.

     Keep the value's words; only which one is reported changes.
   - The Storage page's table says block sharing is Linux's, and that a copy on macOS or Windows takes the project's size. The comment at `workspace.rs:416` says what the copy does.
   - Whether macOS and Windows should clone is 022d's measurement.
   - **Tests:** the reported value per platform, by `cfg`.
2. **Windows: a data directory's sandbox profile does not outlive it** (decision 13; REQ-CONF-008).
   - Every runtime start creates an AppContainer profile named after its data directory (`app.rs:901`, `toolchain.rs:248-255`, `confine/windows.rs:595`). Each `mimlys demo` runs in a fresh directory, so each makes a new profile. So does each data directory a person tries.
   - Neither the demo nor `toolchain revoke --all` removes the others. Yet `getting-started.md:274` and `:288`, `what-mimlys-may-do.md:48` and `uninstalling.md:54` and `:82` say the clean-up is complete.
   - **The demo** removes the profile it made when it ends, as it removes its directory.
   - **`toolchain revoke --all`** finds every profile mimlys made, by the name's fixed part, not only the current data directory's. It removes each, and lists what it removed.
   - Read REQ-CONF-008's "including entries whose record was lost", and do the same for profiles.
   - **Tests (Windows):** two demos, then `revoke --all`, leave no profile of mimlys's. A profile of another program is never touched.
3. **Linux: a host tool's processes end when the runtime does** (decision 14; clause K: a tool's whole tree is ended).
   - On the `subreaper` rung (no delegated cgroup), a worker whose input ends (its runtime crashed) returns without ending the tool it ran (`crates/mimlys-exec/src/worker_main.rs:496-500`). Its tree then runs on.
   - The dependency step's worker is started with `record: None` (`crates/mimlys/src/app.rs:957`), so the next start cannot find what it left.
   - **First:** show it. Run a long host tool on the subreaper rung (a test can force the rung; read how the clause tests do), kill the runtime, and look for the tool's processes.
   - **If it happens:**
     - the worker ends its tool's tree when its input ends, by the same path that a cancel takes;
     - the dependency step's worker gets a record, so that the next start finds and ends what it left, as it does for the task worker.
   - **Tests:** the runtime killed mid-tool leaves no process of the tool, on the subreaper rung.
4. **Linux: clause F is reported by what it lacks** (decision 15; P10).
   - Below Landlock ABI 6 (kernels before 6.12), `scope(AbstractUnixSocket)` is dropped as best effort (`crates/mimlys-exec/src/confine/linux.rs:739-745`). The ruleset then reports "partially enforced", and F reads `best_effort (landlock_partial)` (`:188-192`). The tier is then `core` unless `accept_best_effort` names F.
   - Ubuntu 24.04 (6.8) and Debian 12 ship such kernels.
   - **First:** on such a kernel, record `uname -r`, the Landlock ABI, and `mimlys status` (the tier and each clause). Read whether the scope is the only part dropped.
   - **If it is, and the seccomp guard refuses Unix sockets there:** F is whole. The test `req_conf_005_unix_sockets_are_refused_below_landlock_abi_9` says the guard does, so report F as enforced, naming both primitives (`landlock+…`, as `:186` already does).
   - **If something else is dropped,** or the guard does not hold, the report is right. Then external design §13.3 and `reference/host-tools.md:30-33`, `:50-51` say what such a kernel gives, and you stop and report.
   - **Tests:** the clause's state from each Landlock status and guard, as a table test of the function at `:180-200`.
5. **The record.**
   - CHANGELOG under the next release's section, "Fixed", one line for each item that changed.
   - The pages named in each item.

## Checks

`cargo test --workspace --all-features`; the clause suites on each platform; `scripts/check-doc-refs.sh`, `check-doc-rules.sh`, `check-req-tests.sh --strict`. CI on the head, every platform, with the skip baselines unchanged, or each change explained.

## What to return

`.git-exclude/review-requests/022c-the-platforms-held-to-their-decisions/README.md`:
- for 3 and 4, what you saw before any change (commands and output);
- each item: done, stopped (with why), or wrong (with what you read);
- the CI run of the head.
