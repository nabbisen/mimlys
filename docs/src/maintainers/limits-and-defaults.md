# Limits and Defaults

**Status:** Baseline 1.0 (2026-10-02), revised 2026-11-10. Fixed by measurement: LIM-S8 (the M2 report: setup under a millisecond per execution, steady state; the worker's start is the separate LIM-X4), and from the [M4 report](./m4-report.md) LIM-C3, LIM-C4, LIM-M2 and LIM-M4 (kept). Fixed by measurement on 2026-11-07: LIM-O7 (investigation D1) and LIM-H6 (011c-5). Fixed by measurement on 2026-11-08: LIM-O8 (011c-6). Fixed by measurement on 2026-11-10: LIM-C1 (the M4 report §7, run B). Fixed by measurement on 2026-11-19: LIM-X5 and LIM-H7 (the [M7b report](./m7b-report.md)). Fixed by measurement on 2026-11-25: LIM-E2 to LIM-E5 (the [M8 report](./m8-report.md)). Provisional: LIM-O11 (RFC 013): its default within its range is not covered by the contract. LIM-O12 to LIM-O14 are design choices (their rows say so). The other values are design choices, not measurements, and change only here.
**Governs:** every number that the [requirements](./requirements.md) and the [external design](./external-design.md) cite by a `LIM-` identifier. The documents never repeat a value; a value changes here only.

"Range" is what an administrator may configure. "fixed" means no configuration changes it. Budgets a user may set per task are bounded by the administrator's ceiling, which is itself within the range.

## Units

| ID | Quantity | Unit |
|---|---|---|
| LIM-U1 | Text budgets | Unicode scalar values (characters), cut only at a character boundary; tokens are used instead where the backend reports them |
| LIM-U2 | Byte budgets | Bytes |
| LIM-U3 | Time | Milliseconds on a monotonic clock for durations; absolute instants as RFC 3339 UTC |
| LIM-U4 | Timestamps in records and output | RFC 3339, UTC, millisecond precision |
| LIM-U5 | Identifiers | UUID version 7, lowercase hyphenated; the CLI accepts any unique prefix |
| LIM-U6 | Hashes | SHA-256 over canonical JSON (keys sorted, no insignificant whitespace, NFC) or over file content; rendered as lowercase hex |

## Task budgets

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-T1 | Steps per task | 40 | 1–1000 | Study: tasks beyond a few attempts signal a defect; local inference is slow |
| LIM-T2 | Consecutive rejections before halt | 3 | 1–20 | A-07 |
| LIM-T3 | Executions per action (1 + runtime retries) | 2 | 1–5 | REQ-TOOL-009 |
| LIM-T4 | Identical consecutive decisions before halt | 3 | 2–10 | M-10; identical means same decision hash with an unchanged workspace snapshot |
| LIM-T5 | Task deadline from creation | 2 h | 1 min – 24 h | Slow local models (study §4) |
| LIM-T6 | Consecutive failed actions before halt | 5 | 1–50 | FR-099 of the draft |

## Decisions and interface sizes

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-D1 | Size of one decision object | 256 KiB | 16 KiB – 4 MiB | R-19; a written file travels inside a decision |
| LIM-D2 | `reason` of a decision | 500 characters | fixed | Shown separately on approval screens |
| LIM-D3 | Plan: items × characters per item | 20 × 200 | fixed | Advisory plan (D-11) |
| LIM-D4 | Goal, question, answer, summary text | 4000 characters | 500–32000 | Context budget |
| LIM-I1 | Tool definitions shown to the model, all tools together | 8000 characters | 2000–32000 | Study: minimize tool prompt text |
| LIM-I2 | Description of one tool | 400 characters | fixed | Clarity rule CLR-8 |
| LIM-I3 | Parameters of one tool | 8 | fixed | CLR-8 |
| LIM-I4 | Nesting depth of a tool's input schema | 2 | fixed | Built-in tools are flat; imported tools up to one nested object |
| LIM-I5 | Length of a notice, hint or error message | 200 characters | fixed | Context budget |
| LIM-I6 | Rendered approval request | 4000 characters | fixed | Readable in a terminal |
| LIM-I7 | Entries returned by `list_dir` or `search_files` | 500 | 50–5000 | Context budget |
| LIM-I8 | Tasks listed in the text of `status --storage` (the JSON lists all) | 10 | 1–1000 | Interface size (handoff 013) |
| LIM-I9 | A string of a rejection's `detail`, and the entries of one of its lists (`visible_tools`, `allowed`), as the model reads it | 200 characters; 32 entries | fixed | Context budget; LIM-I5's length for a string; every tool name stays in the capability note (handoff 002c) |
| LIM-I10 | Name of one parameter of a tool, or of a nested key | 64 characters | fixed | As a tool's name; with LIM-I3 and LIM-I6, every argument of an imported tool can be named on the approval card (handoff 009g) |
| LIM-I11 | Pages of one MCP tool listing | 16 | fixed | rypsok lists in one page (handoff 009g) |
| LIM-I12 | Tools of one MCP server's listing | 256 | fixed | rypsok lists 3; LIM-I1 shows about 20 (handoff 009g) |
| LIM-I13 | Nodes of one imported output schema | 1024 | fixed | rypsok's schemas have 48 to 60 (measured, handoff 009g) |
| LIM-I14 | Entries of one list of an output schema (`properties`, `required`, `enum`, `anyOf`, `oneOf`, `$defs`) | 128 | fixed | rypsok's widest is under 10 (handoff 009g) |
| LIM-I15 | Cost of the alternatives that apply to one value, in visits, references followed | 64 | fixed | rypsok's costliest definition is 14 (measured, handoff 009g) |
| LIM-I16 | Visits of one output validation | 100000 | fixed | Linear in the value once LIM-I15 holds; rypsok's largest answer takes a few hundred (handoff 009g) |
| LIM-I17 | Bytes kept of one line a server writes on standard error | 1024 bytes | fixed | A server's usual line is a few hundred bytes; the rest is read and discarded to the newline (handoff 009h) |
| LIM-I18 | Lines of a server's standard error logged in one LIM-O18 window | 50 | fixed | The log path costs about 3 µs per line; a flood writes at most about 60 KB/s, the rest counted in one line (handoff 009h) |
| LIM-I19 | A tool's result as the model reads it, serialized: an external tool's, and since handoff 013c every built-in tool's, as the last bound of every observation | 8000 characters | fixed | LIM-C1 less LIM-I1 leaves 24 000; the fixed segments, a goal and a plan take up to 9 700; the latest step is never compressed (handoff 009i) |
| LIM-I20 | One imported tool's rendering to the model, alone | 2000 characters | fixed | A quarter of LIM-I1; the built-in tools render to about 4 200, rypsok's `web_search` to 647 (handoff 009i) |
| LIM-I21 | Values of one enumeration in an imported tool's input schema | 128 | fixed | LIM-I14's number, so one bound serves both; LIM-I20 bounds their size (handoff 009i) |
| LIM-I22 | Bytes of one message a server writes on its standard output (one JSON-RPC line), read before it is parsed | 8 MiB | fixed | LIM-W3's size: a server may return what a file the runtime itself reads may hold; past it the message is never held whole, the server is stopped as a server that ended, and the log says why (handoff 013c) |

## Context

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-C1 | Context budget per model request | 32000 characters | 4000 – 1000000 | Measured (M4 report §7, run B, 2026-11-10): at 3.35 characters per token in the `tool_calls` transport, about 9 600 tokens, which with LIM-M2 fits a 16 384-token engine context; the largest request measured was under 12 000 characters; per-backend override |
| LIM-C2 | Observation excerpt (head + tail); also the most `read_file` returns at once (`max_chars`) | 4000 characters (3000 + 1000); `max_chars` at most LIM-I19 | fixed (no configuration key reads it) | Compiler errors cluster at the tail; never above LIM-I19, so one excerpt cannot exceed what the model reads of a result (handoff 013c; the ceiling was 64 000, twice LIM-C1) |
| LIM-C3 | Recent steps kept in full, and the batch in which the oldest summaries are dropped (§15.3) | 6 | 1–50, per effort level (`[effort.<level>] recent_steps`, from 0.13), recorded on the task | Prefix stability |
| LIM-C4 | Summary of a compressed step | 300 characters | fixed | Rule-based summaries (D-12) |
| LIM-C5 | Steps of a forked task's history shown as context | 20 | 1–200 | REQ-TASK-004; the decision and outcome of each, no file content |

## Sandbox

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-S1 | Fuel per execution | 10^10 | 10^6 – 10^12 | Deadline usually fires first; fuel gives determinism |
| LIM-S2 | Deadline of one execution | 30000 ms | 1000 – 600000 | Study |
| LIM-S3 | Memory of one instance | 256 MiB | 16 – 4096 MiB | Study |
| LIM-S4 | Captured stdout and stderr of a script, each (`[sandbox] output_bytes`) | 1 MiB | 64 KiB – 16 MiB | Study; the stored copy is bounded by three times it, and the worker's frame is derived from it (external design 13.1). The maximum was 64 MiB until handoff 004d-5: carried for real since 004d-4, it would cost over a gigabyte of transient memory for one execution |
| LIM-S5 | Size of a module or interpreter | 64 MiB | operator | Interpreter builds are tens of MiB |
| LIM-S6 | Clock granularity visible to the sandbox | 1 ms | fixed | SEC-008 of the draft, R-21 |
| LIM-S7 | Epoch tick | 10 ms | fixed | Study |
| LIM-S8 | Sandbox overhead ratio target | below 5 % | measured in M2 | Study Q-003 |

## Workspace

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-W1 | Workspace size (best effort, measured at write time and step boundaries) | 1 GiB | 64 MiB – 64 GiB | R-18 |
| LIM-W2 | Files in a workspace | 200000 | operator | Manifest size |
| LIM-W3 | Single file written by a tool | 8 MiB | 64 KiB – 1 GiB | Context and snapshot cost |
| LIM-W4 | Materialization exclusions (default) | `.git/`, `.hg/`, `.svn/`, `target/`, `node_modules/` | operator | VCS metadata and build outputs |
| LIM-W5 | Secret patterns excluded from materialization and reading (default) | `.env`, `.env.*`, `*.pem`, `*.key`, `id_*`, `.ssh/`, `.aws/`, `.gnupg/` | operator | R-16, D-22 |
| LIM-W6 | Links a path is resolved through before it is refused (a loop included) | 40 | fixed | What Linux itself follows (`MAXSYMLINKS`); macOS follows 32, Windows 63 (handoff 006c) |

## Concurrency

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-X1 | Tasks in `running` at once, per runtime (a stalled task under a daemon is not counted: no step runs it; external design §19) | 1 | fixed | v1 is sequential (D-11); no configuration changes it. A later scheduler (the daemon theme) may make it configurable; until then a range here would mislead |
| LIM-X2 | Executions in flight, per runtime | 1 | fixed | Memory: LIM-X2 × LIM-S3; no configuration changes it (as LIM-X1) |
| LIM-X3 | Worker or MCP server restarts per task, in one runtime process (external design §11.1): counted for that task alone, never for a start made for no task (a listing), and cleared when the task ends, so that a long-lived process (the daemon, from 0.14) keeps one count per task | 3 | 0–10 | Fault containment |
| LIM-X4 | Worker start, including interpreter compilation | 60000 ms | 5000 – 600000 | Cranelift compiles a multi-megabyte interpreter once per worker |
| LIM-X5 | Executions of one user at once across runtimes (RFC 013 admission) | 2 | 1–16 | Measured (M7b report §3, 2026-11-19): with LIM-H7 at one half, two bounded trees cost each other ×1.02 to ×1.15 and a third ×1.5 to ×1.7 (rule `floor(1 / share)`); where the CPU part is not a bound, the second slot costs ×1.2 to ×2.0, and the default stays 2 for one rule everywhere |
| LIM-X6 | Ended tasks a provider of workspaces remembers by id, so that a late request for an ended task's tools is refused and builds nothing | 1024 | fixed | Design choice (handoff 014a-5, item 2): bounded, so that a runtime that lives for many tasks keeps nothing per task; every caller refuses an ended task before it asks, so the memory catches only a late one |

## Approvals and questions

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-A1 | Expiry of an approval request or question | none | none, 1 min – 7 d | A-11; a waiting task holds no resources |
| LIM-A2 | Pending user items per task | 1 | fixed | One action at a time |

## Persistence and retention

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-P1 | SQLite journal and synchronous mode | WAL, FULL | fixed | D-15 |
| LIM-P2 | Operational blobs (raw outputs) after a task is terminal | no timer: deleted with the task (`task delete`) | — | RFC 006: ownership instead of collection |
| LIM-P3 | Snapshots and workspaces after a task is terminal | no timer: deleted with the task (`task delete`) | — | RFC 006: the user sees the footprint and decides |
| LIM-P4 | Audit events | no timer: kept until `task delete --audit` | — | RFC 006: audit stays longest |
| LIM-P5 | Integrity check at startup | every start | fixed | REQ-PERS-006 |

## Operation and timeouts

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-O1 | Time to exit after a stop signal (except while an action that cannot be undone is in flight: then its own deadline bounds the wait, REQ-CLI-005) | 5000 ms | 1000 – 30000 | Persist, then kill the worker |
| LIM-O2 | Time until a cancelled execution's tree is terminated | 2000 ms | fixed | FR-007 of the draft. No configuration key exists; the range 500 – 10000 the register gave was never true (corrected at the review of 014a-5) |
| LIM-O3 | Wait for the runtime lock before refusing to start | 1000 ms | fixed | Single writer |
| LIM-O4 | Deadline of a built-in tool invocation | 30000 ms | 1000 – 300000 | File operations |
| LIM-O5 | Deadline of an external (MCP) tool invocation | 60000 ms | 1000 – 600000; never below the server's declared maximum | rypsok expectation 5 |
| LIM-O6 | Startup of an MCP server | 15000 ms | 1000 – 120000 | Child process |
| LIM-O7 | Wait for another runtime's write of the same directory's permissions (Windows) | 60000 ms | fixed | Measured (D1, 2026-11-07): one write takes 0.1 s on a near-empty DACL and up to 9 s with hundreds of entries; at the end of the wait the write is refused, never made on a stale base |
| LIM-O8 | Wait for one `xcrun --find <tool>` making `xcrun`'s cache (macOS, an Xcode selected, the cache absent) | 10000 ms | fixed | Measured (011c-6): a first native call 1.9 to 2.9 s, a cached one 0.07 s; past the wait the call is killed, its partial file removed, and `check` and `status` say the cache is missing (external design §13.3) |
| LIM-O9 | Deadline of one download of an interpreter artifact (`interpreters install`) | 120000 ms | fixed | The shipped artifacts are a few MB; a slower link uses `--from FILE` |
| LIM-O10 | Retries of a transient download failure (no connection, timeout, HTTP 429 or 5xx), and the waits before them | 3, after 1 s, 2 s and 4 s | fixed | GitHub's release downloads answered 504 intermittently for an hour on 2026-11-08 (011g's CI) |
| LIM-O11 | Bound of one admission-registry operation (take, return, reap) | 2000 ms | fixed | Provisional (RFC 013); past it the runtime runs unadmitted and says so |
| LIM-O12 | Engine requests in flight per backend endpoint per user (`max_in_flight`) | 1 | 1–16 | One consumer GPU serves one request at a time; nothing in the M7b report argues otherwise (§6) |
| LIM-O13 | Idle time after which a daemon exits (no client connected, and no task running, queued or waiting for the user) | 30 min | 1 min – never (`[runtime] daemon_idle`) | Design choice (RFC 014, Amendment 1, item 10): a daemon with nothing to do costs only memory; a waiting task keeps it |
| LIM-O14 | Wait for a connection to the daemon, and for its hello | 2000 ms | fixed | Design choice (RFC 014, Amendment 1, item 10): a local connect takes microseconds; this fences a daemon that does not answer |
| LIM-O15 | Poll interval of `events --follow` | 500 ms | fixed | Interface latency; a named constant since handoff 013 |
| LIM-O17 | Wait of `events --follow` for a runtime to take the store of a `running` task no runtime holds, before it says `recovery pending` and ends | 5000 ms | fixed | A runtime takes the lock within a process start; ten polls of LIM-O15 (handoff 002d) |
| LIM-O18 | Window of the rate bound on a server's standard error (LIM-I18) | 1000 ms | fixed | One count line per second at most (handoff 009h) |
| LIM-O19 | Wait of a cancel for the step in flight to end (external design §4) | 5000 ms: LIM-O2 + 3000 ms | fixed (follows LIM-O2) | Design choice (reviews of 014a and 014a-5): the step's execution is terminated within LIM-O2, then the step writes its end in the 3000 ms after it |
| LIM-O20 | Size of the daemon's log file before it is rotated | 10 MiB | fixed | Design choice (014c): a bound, so that a long-lived daemon's log cannot fill the disk |
| LIM-O21 | Rotated copies of the daemon's log that are kept | 5 | fixed | Design choice (014c): about 50 MiB in all, the oldest dropped |
| LIM-O22 | Largest frame of the daemon's protocol | 16 MiB | fixed | Design choice (014c, found in the implementation: the register had none for the daemon's own frames): the largest request is a promotion's plan with its text diffs |
| LIM-O23 | Wait of `mimlys daemon start` for the daemon it started to answer a hello | 120000 ms | fixed | Design choice (014c, as LIM-O22): the daemon opens the store, recovers and probes its worker before it listens; LIM-O14 fences a daemon that is up |
| LIM-O24 | Wait of `mimlys daemon stop` for the daemon's answer | 700000 ms | fixed | Design choice (014c, as LIM-O22): an action that cannot be undone is waited for up to its own deadline (REQ-CLI-005, at most 600 s), then the worker is ended |
| LIM-O16 | Grace for an MCP server to end after its standard input closes, before its group is killed | 5000 ms | 500 – 30000; per server `shutdown_ms` | rypsok's graceful shutdown takes up to 3 s by default (its letter of 2026-11-11); LIM-O2's 2 s cut it short |

## Model backend

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-M1 | Deadline of one model request | 600000 ms | 10000 – 3600000 | 3–8 tok/s local inference (study §4) |
| LIM-M2 | Maximum completion tokens | 4096 | 256 – 65536 | Decision plus a written file |
| LIM-M3 | Transport retries of a model request | 2 | 0–5 | Identical request; never a different one |
| LIM-M4 | Backend health probe timeout | 5000 ms | fixed | Startup status; with several backends, one bound for all of them, probed at once (RFC 015, Amendment 1) |

## Effort (RFC 015)

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-E2 | Steps of the fitness probe's mini-task | 8 | fixed | Measured (M8 report §5, 2026-11-25): twice the most steps an `acts` run used (4: a 14B on a CPU `llama-server`; 3 on Ollama) |
| LIM-E3 | Wall time of the fitness probe | 120 s | fixed | Measured (M8 report §5): about 2.7 times the slowest `acts` run (43.9 s, a 14B on 8 threads of a shared CPU), and a wait a person sits through at a prompt; 120 s cut no run of the 24 |
| LIM-E4 | Steps of the `quick` level (`[effort.quick] steps`, shipped) | 22 | 1–1000 (LIM-T1's range) | Measured (M8 report §3.2): twice the longest run of the M4 task that completed (11 steps, a 7B on a CPU `llama-server`). Every run of the 7B measured at 40 steps ends the same at 22: the longest, which did not complete, halted `convergence` at 21. Q1's 12 cut runs of a completing length (5 of 11 runs halted `budget_steps`) |
| LIM-E5 | Deadline of the `quick` level (`[effort.quick] deadline`, shipped) | 10 min | LIM-T5's range | Measured (M8 report §3.2): twice the slowest completed run of the 7B (247.6 s on a capped CPU), rounded up; 22 steps at the slowest step seen (21 s) is 7.7 min |

## Host tools (M6)

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-H1 | Deadline of a host tool execution | 600000 ms | 10000 – 3600000 | Builds and test suites |
| LIM-H2 | Memory of a host tool tree | 2 GiB | 256 MiB – 32 GiB | Compilers |
| LIM-H3 | Processes in a host tool tree | 64 | 1–1024 | Fork-bomb bound |
| LIM-H4 | Captured output of a host tool, each stream | 4 MiB | fixed | Build logs; the code reads no key for it, so the register says fixed (review of 004d-4) |
| LIM-H5 | Names refused directly under a declared read path (REQ-CONF-011) | LIM-W5's patterns, `credentials`, `credentials.*`, `.netrc`, `.npmrc`, `.pypirc`, `.docker/` | fixed | Registry and cloud tokens live beside toolchains (`~/.cargo/credentials.toml`) |
| LIM-H6 | Interval of the macOS tree tracker and its memory and process-count watchdogs (M6c) | 100 ms | fixed | Measured (011c-5, 2026-11-07, `macos-latest`, about 570 processes): one poll 0.8 ms on average, the worker 0.5 to 0.6 % of a CPU while a tool runs; the shorter, the fewer short-lived excursions missed and the more CPU |
| LIM-H7 | CPU share of a host tool tree (clause C's CPU part; `[policy.ceiling] cpu_share`, whole percent of the cores; on macOS the nice value 10) | 50 % of the cores, at least one | 1–100 % (never below one core) | Measured (M7b report §4): the M6a demonstration takes ×1.52 at half of four cores and ×2.57 at one; all cores is no bound. On Windows the Job Object's rate is a share of the whole machine, so the runtime converts (half the cores is 5 000 on any machine) |
