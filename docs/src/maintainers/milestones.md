# Baseline and milestones

**Record:** as of release 0.17.1 (2026-12-31).
It holds the baseline of 2026-10-02 and what each milestone from M0 to M11 had to show to be accepted; the last of them, M11, was released as 0.16.0.
It is not kept up to date.
What holds today is in the [requirements](./requirements.md) and the [external design](./external-design.md); what changed when is in the [CHANGELOG](https://github.com/nabbisen/mimlys/blob/main/CHANGELOG.md).

The baseline is the set of documents of 2026-10-02: the requirements, the external design, the glossary, the limits register and the threat register, with RFCs 001 to 004 accepted.
It replaced the draft documents of the startup phase, which are kept outside the repository; [Disposition of the draft requirements](#disposition-of-the-draft-requirements) accounts for every identifier of the draft requirements.
The baseline gave each requirement a milestone, the one in which it was first verified, and a verification method.
The requirements page does not name the milestone; a row below that says "every requirement marked M1" means those marks, which [The requirements of each milestone](#the-requirements-of-each-milestone) lists.

The milestones M1 to M11 were delivered by these releases, as the CHANGELOG and the RFCs record:

| Milestone | Release | Date |
|---|---|---|
| M0 | the baseline documents, recorded under 0.7.0 | 2026-10-02 |
| M1 to M6b | 0.7.0, the first tagged release; the releases 0.1 to 0.6 were accepted milestones that were never tagged | 2026-11-03 |
| M6c | 0.8.0 | 2026-11-08 |
| M4, against a real model | 0.9.0, to which the run was put off at 0.8.0 | 2026-11-10 |
| M7a | 0.10.0 | 2026-11-15 |
| M7b | 0.12.0 | 2026-11-21 |
| M8 | 0.13.0 | 2026-11-26 |
| M9 | 0.14.0 | 2026-11-30 |
| M10 | 0.15.0 | 2026-12-14 |
| M11 | 0.16.0 | 2026-12-26 |

The releases 0.7.1, 0.11.0, 0.11.1, 0.17.0 and 0.17.1 carry no milestone.

## Acceptance demonstrations

What the baseline asked each milestone to demonstrate.

| Milestone | Demonstration |
|---|---|
| M1 | With the fake backend: create → `act` → validate → approval prompt → execute → observe → `complete`; the process is killed at each of the eight persistence lines of [external design §16.2](./external-design.md) and resumes correctly; `read_file{path: "../../etc/shadow"}` and a non-existent out-of-scope path yield byte-identical `denied` |
| M2 | On Linux, Windows and macOS: a JavaScript infinite loop ends `fuel_exhausted` or `deadline`; an allocation bomb ends `memory_limit`; a print flood ends `output_limit`; `status` shows the tier |
| M3 | A failed `run_script` in `read_write` mode leaves the workspace at its pre-execution snapshot; `promote` refuses a conflicting file and otherwise shows the diff, asks, backs up and applies; a workspace symlink to `/etc` is neither snapshotted nor restored through |
| M4 | A local model repairs a scripted defect in a JavaScript workload within LIM-T1 steps; the prefix of segments 1–4 is byte-stable across steps; the measurement report exists ([M4 report](./m4-report.md)) |
| M5 | `rypsok.web_search` and `rypsok.web_fetch` run under a `network` grant; a `web_fetch` to an ungranted domain is `denied`; `rypsok.engine_status` is not listed to the model |
| M6a, M6b, M6c | `cargo test --offline` of a native project runs under every mandatory clause; `status` lists the clauses enforced; M6b has an exception on Windows, below |
| M7a | A second terminal watches a running task; the storage view sums to what the disk holds; `task prune` frees what it listed |
| M7b | Two runtimes: the second waits and says why; a build stays within its CPU share where the platform bounds it (REQ-CONF-013; on CI, Linux in a delegated cgroup) |
| M8 | The M4 task under each effort level, measured; the fitness probe classifies the models measured so far ([M8 report](./m8-report.md)) |
| M9 | A task is approved from a second terminal; one queue holds the user's tasks |
| M10 | From the README alone on a clean account: install, the demonstration, a model connected and probed, a first task, leaving cleanly; walked on Linux, read on macOS and Windows (RFC 018 decision 10) |
| M11 | Every leaf command's example runs on the three platforms; the M4 task runs end to end through llama.cpp and Ollama with a small pinned model on the three platforms; the release candidate is walked on Linux with a real model (RFC 019) |

**The exception of M6b (0.7.0).**
On Windows the clause suite passes with the probe tool, but `cargo` cannot run inside an AppContainer on current Windows, because the `NUL` device is refused.
This demonstration is therefore not met there.

- It was investigated on 2026-11-03 on Windows Server 2022 and 2025, with the same result on both.
- `NUL`, `\\.\NUL` and `\\?\GLOBALROOT\Device\Null` are refused to the container for read and write.
- `cargo` opens `NUL` as the standard input of every `rustc`.
- No remedy that keeps clauses F, N and P was found, so this is an exception without a remedy.
  It is revisited if Windows changes the container's access to the device.

What a user meets today is in [`cargo` and the `NUL` device](../reference/host-tools.md#cargo-and-the-nul-device).

## Acceptance per milestone

When each milestone counted as accepted.
"The demonstration above" is the row of the same milestone under [Acceptance demonstrations](#acceptance-demonstrations).

| Milestone | Accepted when |
|---|---|
| M0 | REQ-ARCH-002, REQ-ENG-001, REQ-SEC-012, REQ-TEST-014 hold on an empty workspace on all three platforms; the requirements, the external design, the glossary, the limits register and the threat register are baselined; RFCs 001–004 are accepted |
| M1 | Every requirement marked M1 passes; a scripted task runs create → decide → validate → approve → execute → observe → complete with the fakes; killing the process at every persistence point resumes correctly; an out-of-scope path yields `denied` without an existence leak |
| M2 | Every M2 requirement passes on all three platforms; an infinite loop, an allocation bomb and an output flood each end with the correct termination; the overhead report exists |
| M3 | Snapshots, rollback, promotion and unknown-outcome recovery verified; symbolic-link tests pass in both directions |
| M4 | A local model completes a scripted repair of a WASM-targetable workload within budgets; token and prefix measurements reported |
| M5 | rypsok tools run under capability and destination policy; `engine_status` invisible to the model |
| M6a / M6b / M6c | The confinement clause tests pass on the platform; a declared host tool runs offline: the demonstration above, with M6b's exception on Windows |
| M7a | Every M7a requirement passes; the demonstration above |
| M7b | Every M7b requirement passes; the demonstration above |
| M8 | Every M8 requirement passes; the demonstration above |
| M9 | Every M9 requirement passes on the three platforms (a socket on Linux and macOS, a named pipe on Windows); the demonstration above |
| M10 | Every M10 requirement passes; the demonstration above |
| M11 | REQ-PERS-003, REQ-CLI-005, REQ-APR-007, REQ-ENG-009, REQ-MAIN-001 and REQ-ARCH-007, as RFC 019 amended them, pass on the three platforms; the demonstration above |

RFC 019 also amended REQ-ARCH-004 (its second amendment), REQ-MDL-010 (decision 4) and REQ-CFG-007 (decision 7), which the M11 row does not list.

## The requirements of each milestone

The baseline gave each requirement one or more milestones, in its heading.
This list is those marks, as the headings carried them at commit `1ab0b16`, before they left the requirements page.
A requirement with two marks is listed under both.
The rows of [Acceptance per milestone](#acceptance-per-milestone) that say "every requirement marked M1", or "every M2 requirement", mean these lists.

**M0** (5): REQ-ARCH-002, REQ-SEC-012, REQ-ENG-001, REQ-ENG-002, REQ-TEST-014.

**M1** (116): REQ-ARCH-001, REQ-ARCH-004, REQ-ARCH-006, REQ-TASK-001, REQ-TASK-002, REQ-TASK-003, REQ-TASK-005, REQ-TASK-006, REQ-TASK-007, REQ-TASK-008, REQ-TASK-009, REQ-TASK-010, REQ-TASK-011, REQ-TASK-012, REQ-DEC-001, REQ-DEC-002, REQ-DEC-003, REQ-DEC-004, REQ-DEC-005, REQ-DEC-006, REQ-DEC-007, REQ-DEC-008, REQ-DEC-009, REQ-DEC-010, REQ-DEC-011, REQ-DEC-012, REQ-CAP-002, REQ-CAP-003, REQ-CAP-004, REQ-CAP-005, REQ-CAP-007, REQ-CAP-008, REQ-CAP-009, REQ-CAP-010, REQ-APR-001, REQ-APR-002, REQ-APR-003, REQ-APR-004, REQ-APR-005, REQ-APR-006, REQ-APR-007, REQ-APR-009, REQ-APR-010, REQ-TOOL-001, REQ-TOOL-002, REQ-TOOL-003, REQ-TOOL-004, REQ-TOOL-005, REQ-TOOL-006, REQ-TOOL-007, REQ-TOOL-008, REQ-TOOL-009, REQ-WS-001, REQ-WS-002, REQ-WS-003, REQ-WS-008, REQ-WS-011, REQ-CTX-002, REQ-CTX-005, REQ-CTX-006, REQ-CTX-007, REQ-CTX-008, REQ-CTX-009, REQ-PERS-001, REQ-PERS-002, REQ-PERS-003, REQ-PERS-004, REQ-PERS-005, REQ-PERS-006, REQ-PERS-007, REQ-PERS-012, REQ-SCHED-001, REQ-SCHED-002, REQ-SCHED-004, REQ-SCHED-005, REQ-OBS-001, REQ-OBS-002, REQ-OBS-003, REQ-OBS-004, REQ-OBS-008, REQ-SEC-005, REQ-SEC-008, REQ-SEC-009, REQ-SEC-013, REQ-PRIV-001, REQ-PRIV-002, REQ-PRIV-003, REQ-PRIV-004, REQ-MDL-001, REQ-MDL-002, REQ-CFG-001, REQ-CFG-002, REQ-CFG-003, REQ-CFG-004, REQ-CFG-005, REQ-CFG-006, REQ-CLI-001, REQ-CLI-002, REQ-CLI-003, REQ-CLI-004, REQ-CLI-005, REQ-PLAT-002, REQ-PLAT-004, REQ-ENG-004, REQ-TEST-002, REQ-TEST-003, REQ-TEST-004, REQ-TEST-005, REQ-TEST-006, REQ-TEST-007, REQ-TEST-011, REQ-TEST-015, REQ-TEST-016, REQ-TEST-017, REQ-MAIN-001, REQ-MAIN-002.

**M2** (27): REQ-ARCH-007, REQ-ARCH-008, REQ-TOOL-003, REQ-SBX-001, REQ-SBX-002, REQ-SBX-003, REQ-SBX-004, REQ-SBX-005, REQ-SBX-006, REQ-SBX-007, REQ-SBX-008, REQ-SBX-009, REQ-SBX-010, REQ-SBX-011, REQ-SBX-012, REQ-CONF-001, REQ-CONF-002, REQ-CONF-003, REQ-CONF-009, REQ-CONF-010, REQ-SCHED-003, REQ-OBS-006, REQ-SEC-006, REQ-CLI-006, REQ-PLAT-003, REQ-TEST-008, REQ-TEST-013.

**M3** (17): REQ-TASK-004, REQ-TOOL-010, REQ-WS-004, REQ-WS-005, REQ-WS-006, REQ-WS-007, REQ-WS-009, REQ-WS-010, REQ-WS-012, REQ-PERS-007, REQ-PERS-009, REQ-PERS-010, REQ-PERS-011, REQ-OBS-005, REQ-PRIV-006, REQ-TEST-007, REQ-TEST-009.

**M4** (14): REQ-CTX-001, REQ-CTX-003, REQ-CTX-004, REQ-CTX-010, REQ-OBS-003, REQ-OBS-007, REQ-SEC-010, REQ-PRIV-005, REQ-MDL-003, REQ-MDL-004, REQ-MDL-005, REQ-MDL-006, REQ-MDL-009, REQ-TEST-010.

**M5** (12): REQ-ARCH-007, REQ-PRIV-005, REQ-MCP-001, REQ-MCP-002, REQ-MCP-003, REQ-MCP-004, REQ-MCP-005, REQ-MCP-006, REQ-MCP-007, REQ-MCP-008, REQ-MCP-009, REQ-TEST-012.

**M6a** (8): REQ-CONF-004, REQ-CONF-005, REQ-CONF-006, REQ-CONF-007, REQ-CONF-008, REQ-CONF-011, REQ-CONF-012, REQ-TEST-013.

**M6b** (3): REQ-CONF-005, REQ-CONF-011, REQ-TEST-013.

**M6c** (2): REQ-CONF-005, REQ-TEST-013.

**M6 (without a letter)** (1): REQ-PLAT-003.

**M7a** (4): REQ-WS-013, REQ-WS-014, REQ-PERS-013, REQ-CLI-007.

**M7b** (4): REQ-CONF-013, REQ-SCHED-006, REQ-SCHED-007, REQ-OBS-009.

**M8** (9): REQ-TASK-013, REQ-TASK-015, REQ-PERS-015, REQ-OBS-010, REQ-MDL-010, REQ-MDL-011, REQ-CFG-007, REQ-CLI-009, REQ-MAIN-006.

**M9** (5): REQ-ARCH-009, REQ-PERS-014, REQ-SCHED-008, REQ-SEC-016, REQ-CLI-008.

**M10** (7): REQ-CLI-010, REQ-CLI-011, REQ-CLI-012, REQ-ENG-007, REQ-ENG-008, REQ-ENG-009, REQ-ENG-010.

**All (the requirement holds at every milestone)** (26): REQ-ARCH-003, REQ-ARCH-005, REQ-CAP-001, REQ-CAP-006, REQ-APR-008, REQ-PERS-008, REQ-SEC-001, REQ-SEC-002, REQ-SEC-003, REQ-SEC-004, REQ-SEC-007, REQ-SEC-011, REQ-SEC-014, REQ-SEC-015, REQ-MDL-007, REQ-MDL-008, REQ-MCP-010, REQ-PLAT-001, REQ-ENG-003, REQ-ENG-005, REQ-ENG-006, REQ-TEST-001, REQ-TEST-018, REQ-MAIN-003, REQ-MAIN-004, REQ-MAIN-005.

## Disposition of the draft requirements

Every identifier of the draft requirements specification (kept outside the repository) is accounted for.
The identifiers `D-nn`, `C-nn`, `M-nn`, `R-nn`, `A-nn`, `X-nn`, `T-nn` and `K-nn` name decisions and findings of the startup phase, which is kept outside the repository too.
"→" names the surviving requirement;
"merged" means the content lives in the named requirement without its own identifier;
"informative" means the content moved to the page Architecture or to the roadmap;
"dropped" names the reason.

| Draft | Disposition |
|---|---|
| G-01 … G-10 | Principles P1–P10 and requirements §1; G-01 "state machine and/or DAG" resolved by D-11 (linear plan, DR-001) |
| NG-01 … NG-07 | requirements §1 non-goals |
| P-01 … P-10 | Principles P1–P10 |
| FR-001 … FR-004 | → REQ-TASK-001, REQ-TASK-002, REQ-TASK-002, REQ-PERS-003 |
| FR-005, FR-006 | → REQ-PERS-004, REQ-PERS-007 (checkpoint = step boundary + snapshot, glossary) |
| FR-007, FR-038, FR-105 | → REQ-TASK-006, REQ-TOOL-007, REQ-SCHED-004 (duplicates merged) |
| FR-008, FR-009 | → REQ-TASK-009, REQ-TASK-008 |
| FR-010, FR-025, FR-099 | → REQ-TASK-007, REQ-DEC-010 (duplicates merged) |
| FR-011 … FR-017 | → REQ-DEC-011 (advisory plan); DAG, dependencies and parallelism deferred as DR-001 (D-11) |
| FR-018 … FR-022 | → REQ-DEC-001, REQ-ARCH-004, REQ-DEC-002, REQ-ARCH-005, REQ-CTX-009 |
| FR-023, FR-024, FR-095, FR-096 | → REQ-TOOL-009, REQ-TASK-008 |
| FR-026 … FR-032 | → REQ-MDL-004, REQ-DEC-003, REQ-DEC-006, REQ-DEC-007, REQ-CAP-001, REQ-SEC-003, REQ-DEC-008/009 |
| FR-033 … FR-040 | → REQ-TOOL-001, REQ-TOOL-001, REQ-ARCH-005, REQ-TOOL-005, REQ-TOOL-006, REQ-TOOL-007, REQ-CONF-001/REQ-SBX-001, REQ-ARCH-004 |
| FR-041 … FR-051 | → REQ-SBX-001, REQ-SBX-001, REQ-SBX-010 (adapters), REQ-SBX-004, REQ-SBX-004, REQ-SBX-004, REQ-SBX-004, REQ-SEC-006, D-13 (no built-in network; DR-006), REQ-SBX-005, REQ-SBX-005 |
| FR-052 … FR-056 | → REQ-SBX-002, REQ-SBX-002, REQ-SBX-002, REQ-SBX-002, REQ-SBX-003 |
| FR-057 … FR-059 | → REQ-SBX-003, REQ-SBX-011, REQ-TOOL-002 (causes), REQ-DEC-009 |
| FR-060 … FR-067 | → REQ-WS-001, REQ-WS-002, REQ-WS-004, REQ-WS-006, REQ-TOOL-010, REQ-TOOL-010, REQ-TOOL-001 (idempotent flag), REQ-PERS-009 |
| FR-068 … FR-074 | → REQ-CTX-001, REQ-CTX-001, REQ-CTX-004, REQ-CTX-003, REQ-CTX-003, REQ-CTX-003, REQ-CTX-006 |
| FR-075 … FR-080 | → REQ-PERS-001, REQ-PERS-001, REQ-PERS-001, REQ-PERS-003, DR-009, DR-009 |
| FR-081 … FR-087 | → REQ-CAP-001, REQ-CAP-001, REQ-CAP-001, REQ-CAP-002, REQ-CAP-009, REQ-CAP-004, REQ-CAP-005 |
| FR-088 … FR-093 | → REQ-APR-001, REQ-TOOL-002 (effects replace destructive classification), REQ-DEC-004, REQ-APR-006, REQ-OBS-001, REQ-APR-008 |
| FR-094, FR-097, FR-098, FR-100 | → REQ-TOOL-002, REQ-DEC-009, REQ-TOOL-010, REQ-PERS-007 |
| FR-101 … FR-106 | → REQ-ARCH-003 (Tokio decided), DR-001, REQ-SCHED-003, REQ-SCHED-001, REQ-SCHED-004, REQ-SCHED-005 |
| FR-107 … FR-122 | → REQ-OBS-003 and REQ-SBX-009/REQ-SBX-011/REQ-CTX-010; FR-116 token density is a derived metric of REQ-OBS-003 |
| NFR-001 … NFR-016 | → P1, P4, requirements §1, P1, REQ-PERS-007, P5, REQ-ARCH-001, REQ-ARCH-004, REQ-SBX-009, REQ-OBS-001, REQ-OBS-001, REQ-TOOL-008, REQ-SBX-004, REQ-CAP-006, REQ-PLAT-002, REQ-ARCH-002 |
| SEC-001 … SEC-012 | → REQ-SEC-001, REQ-SEC-002, REQ-CAP-001, REQ-SBX-004, REQ-SEC-006, REQ-SBX-002, REQ-SEC-005, REQ-SBX-004, REQ-PRIV-001, REQ-TOOL-008, REQ-OBS-001, REQ-SBX-012 |
| §22 threat table | → threat register THR-01 … THR-34 |
| §23 data model, §24 lifecycles | → external design §5–§8, §14, §16; `priority`, `parent_task_id`, `cpu_time_ms` dropped (A-13); `suggested_fix` dropped: the runtime does not author advice to the model, rejections carry fixed hints (T-05) |
| §25 external interfaces | → REQ-ARCH-004 and external design §4; `submit_decision`, `validate_action`, `execute_action`, `observe_result` removed from the control API (C-10) |
| LLM-001 … LLM-004 | → REQ-MDL-001, REQ-MDL-001, REQ-MDL-004, REQ-CTX-001 |
| §27 hardware figures | Informative; not requirements |
| §28 configurable limits | → limits register |
| REL-001 … REL-006 | → REQ-PERS-003, REQ-PERS-007, REQ-PERS-008 (rewritten as an absolute rule, R-11), REQ-TOOL-009, REQ-SCHED-005, REQ-OBS-001 |
| §30 configuration | → REQ-CFG-001 … REQ-CFG-004 |
| LOG-001 … LOG-007 | → REQ-OBS-004, REQ-OBS-001, REQ-OBS-001, REQ-OBS-004, REQ-OBS-001, REQ-OBS-001, REQ-PRIV-002 |
| §32 testing | → REQ-TEST-001 … REQ-TEST-017 |
| AC-001 … AC-012 | → Acceptance per milestone (M1: AC-001, 002, 003, 006, 010, 011, 012; M2: AC-004, 005; M3: AC-007, 008; M4: AC-009) |
| Q-001 … Q-006 | → REQ-OBS-003 metrics and the measurement reports of REQ-SBX-009, REQ-CTX-010 |
| §35 phases | → the milestones of this page (D-23) |
| ACST-001 … ACST-007 | → REQ-ARCH-001, REQ-ARCH-005, REQ-SBX-001, REQ-PERS-003, REQ-TOOL-010, REQ-CTX-002, REQ-ARCH-004 |
| TBD-001 … TBD-014 | → decisions D-15, D-01, D-02, D-15, D-08, D-16, REQ-SBX-001, D-13, DR-009, DR-013, REQ-PERS-010, DR-002, DR-003, REQ-SEC-001 |
| Draft external design EXT-TBD-001 … 010 | → DR-002, DR-003, D-18, REQ-CFG-004, D-08, REQ-PERS-002, D-13, REQ-PRIV-003, DR-010, out of scope |
