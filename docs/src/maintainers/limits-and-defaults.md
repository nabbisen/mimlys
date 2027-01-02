# Limits and Defaults

**Status:** a living document: it describes the latest release; what changed when is in the CHANGELOG.
First baseline 2026-10-02.

**Governs:** every number that the [requirements](./requirements.md) and the [external design](./external-design.md) cite by a `LIM-` identifier.
A value is set here, and a page that gives it names the same value.

A row whose Basis links a report is fixed by the measurement in that report; the other values are design choices.
A limit's default is not covered by the contract, within the limit's range ([the contract](./contract.md)).
LIM-O11, which has no range, is provisional: its default is not covered either.

"Range" depends on whether the row has a configuration key.
For a row with a key, the range is what the key admits.
For a row marked "no key", it is the bound within which a later release may move the default: it is not a setting.
"fixed" means the value is a constant of the program, with no key and no range.
The administrator's ceiling, `[policy.ceiling] max_steps` (LIM-T7), bounds the step budget a profile, a level, a new task or an extension may set; it is itself within LIM-T1's range.
The other budgets a user may set per task are bounded by their own range.

## Units

| ID | Quantity | Unit |
|---|---|---|
| LIM-U1 | Text budgets | Unicode scalar values (characters), cut only at a character boundary; tokens are used instead where the backend reports them |
| LIM-U2 | Byte budgets | Bytes |
| LIM-U3 | Time | Milliseconds on a monotonic clock for durations; absolute instants as RFC 3339 UTC |
| LIM-U4 | Timestamps in records and output | RFC 3339, UTC, millisecond precision, within the years −9999 to 9999 (`INSTANT_MIN_MILLIS` and `INSTANT_MAX_MILLIS` of `clock.rs`); an instant outside is refused |
| LIM-U5 | Identifiers | UUID version 7, lowercase hyphenated; a command accepts a unique prefix of at least four characters |
| LIM-U6 | Hashes | SHA-256 over canonical JSON (keys sorted, no insignificant whitespace, NFC) or over file content; rendered as lowercase hex |

## Task budgets

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-T1 | Steps per task | 40 | 1–1000 | Tasks beyond a few attempts signal a defect; local inference is slow |
| LIM-T2 | Consecutive rejections before halt | 3 | 1–20 | Three refusals in a row mean the hint did not help; the task halts for the user |
| LIM-T3 | Executions per action (1 + runtime retries) | 2 | 1–5 | REQ-TOOL-009 |
| LIM-T4 | Identical consecutive decisions before halt | 3 | 2–10 | A model that proposes the same decision again with nothing changed is looping; identical means the same decision hash with an unchanged workspace snapshot |
| LIM-T5 | Task deadline from creation | 2 h | 1 min – 24 h | Local inference is slow (3 to 8 tokens a second) |
| LIM-T6 | Consecutive failed actions before halt | 5 | 1–50 | Five failed actions in a row mean the task is not progressing; the task halts for the user |
| LIM-T7 | The ceiling's step budget: the highest `steps` a profile, a level or a new task may have, and the highest a `task resume --extend-steps` may raise a task's limit to (`[policy.ceiling] max_steps`) | 200 | 1–1000 (LIM-T1's range) | Design choice: the shipped ceiling; a `steps` above it is refused |

## Decisions and interface sizes

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-D1 | Size of one decision object | 256 KiB | 16 KiB – 4 MiB, no key | A written file travels inside a decision |
| LIM-D2 | `reason` of a decision | 500 characters | fixed | Shown separately on approval screens |
| LIM-D3 | Plan: items × characters per item | 20 × 200 | fixed | The plan is advisory: it grants nothing |
| LIM-D4 | Goal, question, answer, summary text | 4000 characters | 500–32000, no key | Context budget |
| LIM-I1 | Tool definitions shown to the model, all tools together | 8000 characters | 2000–32000, no key | The less tool prompt text, the more room for the task |
| LIM-I2 | Description of one tool | 400 characters | fixed | Clarity rule CLR-8 |
| LIM-I3 | Parameters of one tool | 8 | fixed | CLR-8 |
| LIM-I4 | Nesting depth of a tool's input schema | 2 | fixed | Built-in tools are flat; imported tools up to one nested object |
| LIM-I5 | Length of a notice, hint or error message | 200 characters | fixed | Context budget |
| LIM-I6 | Rendered approval request | 4000 characters | fixed | Readable in a terminal |
| LIM-I7 | Entries returned by `list_dir` or `search_files` | 500 | 50–5000, no key | Context budget |
| LIM-I8 | Tasks listed in the text of `status --storage` (the JSON lists all) | 10 | 1–1000, no key | Interface size |
| LIM-I9 | A string of a rejection's `detail`, and the entries of one of its lists (`visible_tools`, `allowed`), as the model reads it | 200 characters; 32 entries | fixed | Context budget; LIM-I5's length for a string; every tool name stays in the capability note |
| LIM-I10 | Name of one parameter of a tool, or of a nested key | 64 characters | fixed | As a tool's name; with LIM-I3 and LIM-I6, every argument of an imported tool can be named on the approval card |
| LIM-I11 | Pages of one MCP tool listing | 16 | fixed | rypsok lists in one page |
| LIM-I12 | Tools of one MCP server's listing | 256 | fixed | rypsok lists 3; LIM-I1 shows about 20 |
| LIM-I13 | Nodes of one imported output schema | 1024 | fixed | rypsok's schemas have 48 to 60 (measured) |
| LIM-I14 | Entries of one list of an output schema (`properties`, `required`, `enum`, `anyOf`, `oneOf`, `$defs`) | 128 | fixed | rypsok's widest is under 10 |
| LIM-I15 | Cost of the alternatives that apply to one value, in visits, references followed | 64 | fixed | rypsok's costliest definition is 14 (measured) |
| LIM-I16 | Visits of one output validation | 100000 | fixed | Linear in the value once LIM-I15 holds; rypsok's largest answer takes a few hundred |
| LIM-I17 | Bytes kept of one line a server writes on standard error | 1024 bytes | fixed | A server's usual line is a few hundred bytes; the rest is read and discarded to the newline |
| LIM-I18 | Lines of a server's standard error logged in one LIM-O18 window | 50 | fixed | The log path costs about 3 µs per line; a flood writes at most about 60 KB/s, the rest counted in one line |
| LIM-I19 | A tool's result as the model reads it, serialized: an external tool's and every built-in tool's, as the last bound of every observation | 8000 characters | fixed | LIM-C1 less LIM-I1 leaves 24 000; the fixed segments, a goal and a plan take up to 9 700; the latest step is never compressed |
| LIM-I20 | One imported tool's rendering to the model, alone | 2000 characters | fixed | A quarter of LIM-I1; the built-in tools render to about 4 200, rypsok's `web_search` to 647 |
| LIM-I21 | Values of one enumeration in an imported tool's input schema | 128 | fixed | LIM-I14's number, so one bound serves both; LIM-I20 bounds their size |
| LIM-I22 | Bytes of one message a server writes on its standard output (one JSON-RPC line), read before it is parsed | 8 MiB | fixed | LIM-W3's size: a server may return what a file the runtime itself reads may hold; past it the message is never held whole, the server is stopped as a server that ended, and the log says why |

## Context

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-C1 | Context budget per model request | 32000 characters | 4000 – 1000000; per-backend override | Measured on a local model through native tool calls ([the M4 report](./m4-report.md)): at 3.35 characters per token in the `tool_calls` transport, about 9 600 tokens, which with LIM-M2 fits a 16 384-token engine context; the largest request measured was under 12 000 characters |
| LIM-C2 | Observation excerpt (head + tail); also `read_file`'s default `max_chars` | 4000 characters (3000 + 1000); `max_chars` at most LIM-I19 | fixed (no configuration key reads it) | Compiler errors cluster at the tail; never above LIM-I19, so one excerpt cannot exceed what the model reads of a result |
| LIM-C3 | Recent steps kept in full, and the batch in which the oldest summaries are dropped (§15.3) | 6 | 1–50, per effort level (`[effort.<level>] recent_steps`), recorded on the task | Prefix stability: six full steps cover a read, a run, an edit and a re-run, and the batch keeps the history segment stable (measured in [the M4 report](./m4-report.md)) |
| LIM-C4 | Summary of a compressed step | 300 characters | fixed | Rule-based summaries: every summary of the measured runs rendered within it with the first line present ([the M4 report](./m4-report.md)) |
| LIM-C5 | Steps of a forked task's history shown as context | 20 | 1–200, no key | REQ-TASK-004; the decision and outcome of each, no file content |

## Sandbox

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-S1 | Fuel per execution | 10^10 | 10^6 – 10^12 | The deadline usually fires first; fuel gives determinism |
| LIM-S2 | Deadline of one execution | 30000 ms | 1000 – 600000 | The wall-clock bound on one execution; it usually ends a runaway before the fuel does (LIM-S1) |
| LIM-S3 | Memory of one instance | 256 MiB | 16 – 4096 MiB | The interpreters' heap; with LIM-X2, at most LIM-X2 × LIM-S3 |
| LIM-S4 | Captured stdout and stderr of a script, each (`[sandbox] output_bytes`) | 1 MiB | 64 KiB – 16 MiB | The stored copy is bounded by three times it, and the worker's frame is derived from it (external design 13.1); a larger bound would cost over a gigabyte of transient memory for one execution |
| LIM-S5 | Size of a module or interpreter | 64 MiB | fixed | Interpreter builds are tens of MiB |
| LIM-S6 | Clock granularity visible to the sandbox | 1 ms | fixed | A coarse clock narrows timing side channels (THR-19) |
| LIM-S7 | Epoch tick | 10 ms | fixed | The granularity at which the sandbox notices its deadline (LIM-S2) |
| LIM-S8 | Sandbox overhead ratio target | below 5 % | fixed | Measured on the development of 0.7 (2026-10): setup under a millisecond per execution, steady state; the worker's start is the separate LIM-X4 |

## Workspace

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-W1 | Workspace size (best effort, measured at write time and step boundaries) | 1 GiB | 64 MiB – 64 GiB | A project's source with room for a task's changes; best effort, so a write can overshoot between boundaries |
| LIM-W2 | Files in a workspace | 200000 | at least 1 (`[workspace] max_files`) | Manifest size |
| LIM-W3 | Single file written by a tool | 8 MiB | 64 KiB – 1 GiB, no key | Context and snapshot cost |
| LIM-W4 | Materialization exclusions (default) | `.git/`, `.hg/`, `.svn/`, `target/`, `node_modules/` | any list of patterns that compile (`[policy.exclusions] materialize`) | VCS metadata and build outputs |
| LIM-W5 | Secret patterns excluded from materialization and reading (default) | `.env`, `.env.*`, `*.pem`, `*.key`, `id_*`, `.ssh/`, `.aws/`, `.gnupg/` | any list of patterns that compile (`[policy.exclusions] secrets`) | Secrets stay out of the workspace and out of what the model reads (THR-16) |
| LIM-W6 | Links a path is resolved through before it is refused (a loop included) | 40 | fixed | What Linux itself follows (`MAXSYMLINKS`); macOS follows 32, Windows 63 |

## Concurrency

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-X1 | Tasks in `running` at once, per runtime (a stalled task under a daemon is not counted: no step runs it; external design §19) | 1 | fixed | Tasks run one at a time per runtime; no configuration changes it. A later release may make it configurable; until then a range here would mislead |
| LIM-X2 | Executions in flight, per runtime | 1 | fixed | Memory: LIM-X2 × LIM-S3; no configuration changes it (as LIM-X1) |
| LIM-X3 | Worker or MCP server restarts per task, in one runtime process (external design §11.1): counted for that task alone, never for a start made for no task (a listing), and cleared when the task ends, so that a long-lived process (the daemon) keeps one count per task | 3 | 0–10, no key | Fault containment |
| LIM-X4 | Worker start, including interpreter compilation | 60000 ms | 5000 – 600000, no key | Cranelift compiles a multi-megabyte interpreter once per worker |
| LIM-X5 | Executions of one user at once across runtimes (admission, RFC 013) | 2 | 1–16 | Measured ([the M7b report](./m7b-report.md), §3): with LIM-H7 at one half, two bounded trees cost each other ×1.02 to ×1.15 and a third ×1.5 to ×1.7 (rule `floor(1 / share)`); where the CPU part is not a bound, the second slot costs ×1.2 to ×2.0, and the default stays 2 for one rule everywhere |
| LIM-X6 | Ended tasks a provider of workspaces remembers by id, so that a late request for an ended task's tools is refused and builds nothing | 1024 | fixed | Design choice: bounded, so that a runtime that lives for many tasks keeps nothing per task; every caller refuses an ended task before it asks, so the memory catches only a late one |

## Approvals and questions

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-A1 | Expiry of an approval request or question | none | none, or 1 min – 7 d, no key | A wait for you does not expire in this release: no configuration sets an expiry, and `approval_expired` and `question_expired` stay in the covered vocabulary. A waiting task holds no resources |
| LIM-A2 | Pending user items per task | 1 | fixed | One action at a time |

## Persistence and retention

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-P1 | SQLite journal and synchronous mode | WAL, FULL | fixed | Durability before speed: a committed step survives a crash |
| LIM-P2 | Operational blobs (raw outputs) after a task is terminal | no timer: deleted with the task (`task delete`) | — | RFC 006: ownership instead of collection |
| LIM-P3 | Snapshots and workspaces after a task is terminal | no timer: deleted with the task (`task delete`) | — | RFC 006: the user sees the footprint and decides |
| LIM-P4 | Audit events | no timer: kept until `task delete --audit` | — | RFC 006: audit stays longest |
| LIM-P5 | Integrity check at startup | every start | fixed | REQ-PERS-006 |

## Operation and timeouts

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-O1 | Time to exit after a stop signal (except while an action that cannot be undone is in flight: then its own deadline bounds the wait, REQ-CLI-005) | 5000 ms | 1000 – 30000, no key | Persist, then kill the worker |
| LIM-O2 | Time until a cancelled execution's tree is terminated | 2000 ms | fixed | A cancel waits this long for the execution's tree to end before it is terminated |
| LIM-O3 | Wait for the runtime lock before refusing to start | 1000 ms | fixed | Single writer |
| LIM-O4 | Deadline of a built-in tool invocation | 30000 ms | 1000 – 300000, no key | File operations |
| LIM-O5 | Deadline of an external (MCP) tool invocation | 60000 ms | 1000 – 600000; never below the server's declared maximum | rypsok's expectation of the client |
| LIM-O6 | Startup of an MCP server | 15000 ms | 1000 – 120000 | Child process |
| LIM-O7 | Wait for another runtime's write of the same directory's permissions (Windows) | 60000 ms | fixed | Measured on a Windows runner ([the M6b report](./m6b-report.md)): one write takes 0.1 s on a near-empty DACL and up to 9 s with hundreds of entries; at the end of the wait the write is refused, never made on a stale base |
| LIM-O8 | Wait for one `xcrun --find <tool>` making `xcrun`'s cache (macOS, an Xcode selected, the cache absent) | 10000 ms | fixed | Measured on macOS ([the M6c report](./m6c-report.md)): a first native call 1.9 to 2.9 s, a cached one 0.07 s; past the wait the call is killed, its partial file removed, and `check` and `status` say the cache is missing (external design §13.3) |
| LIM-O9 | Deadline of one download of an interpreter artifact (`interpreters install`) | 120000 ms | fixed | The shipped artifacts are a few MB; a slower link uses `--from FILE` |
| LIM-O10 | Retries of a transient download failure (no connection, timeout, HTTP 429 or 5xx), and the waits before them | 3, after 1 s, 2 s and 4 s | fixed | GitHub's release downloads answer 504 intermittently at times; a retry with a growing wait rides it out |
| LIM-O11 | Bound of one admission-registry operation (take, return, reap) | 2000 ms | fixed | Provisional (RFC 013); past it the runtime runs unadmitted and says so |
| LIM-O12 | Engine requests in flight per backend endpoint per user (`max_in_flight`) | 1 | 1–16 | One consumer GPU serves one request at a time; nothing in [the M7b report](./m7b-report.md) (§6) argues otherwise |
| LIM-O13 | Idle time after which a daemon exits (no client connected, and no task running, queued or waiting for the user) | 30 min | 1 min – 7 d, or `never` (`[runtime] daemon_idle`) | Design choice: a daemon with nothing to do costs only memory; a waiting task keeps it |
| LIM-O14 | Wait for a connection to the daemon, and for its hello | 2000 ms | fixed | Design choice: a local connect takes microseconds; this fences a daemon that does not answer |
| LIM-O15 | Poll interval of `events --follow` | 500 ms | fixed | Interface latency |
| LIM-O16 | Grace for an MCP server to end after its standard input closes, before its group is killed | 5000 ms | 500 – 30000; per server `shutdown_ms` | rypsok's graceful shutdown takes up to 3 s by default; LIM-O2's 2 s cut it short |
| LIM-O17 | Wait of `events --follow` for a runtime to take the store of a `running` task no runtime holds, before it says `recovery pending` and ends | 5000 ms | fixed | A runtime takes the lock within a process start; ten polls of LIM-O15 |
| LIM-O18 | Window of the rate bound on a server's standard error (LIM-I18) | 1000 ms | fixed | One count line per second at most |
| LIM-O19 | Wait of a cancel for the step in flight to end (external design §4) | 5000 ms: LIM-O2 + 3000 ms | fixed (follows LIM-O2) | Design choice: the step's execution is terminated within LIM-O2, then the step writes its end in the 3000 ms after it |
| LIM-O20 | Size of the daemon's log file before it is rotated | 10 MiB | fixed | Design choice: a bound, so that a long-lived daemon's log cannot fill the disk |
| LIM-O21 | Rotated copies of the daemon's log that are kept | 5 | fixed | Design choice: about 50 MiB in all, the oldest dropped |
| LIM-O22 | Largest frame of the daemon's protocol | 16 MiB | fixed | Design choice: the largest request is a promotion's plan with its text diffs |
| LIM-O23 | Wait of `mimlys daemon start` for its daemon's hello; also an on-demand start's wait for another holder of the store, and `mimlys daemon stop`'s wait for the store to be let go | 120000 ms | fixed | Design choice: the daemon opens the store, recovers and probes its worker before it listens; LIM-O14 fences a daemon that is up |
| LIM-O24 | Wait of `mimlys daemon stop` for the daemon's answer | 700000 ms | fixed | Design choice: an action that cannot be undone is waited for up to its own deadline (REQ-CLI-005, at most 600 s), then the worker is ended |

## Model backend

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-M1 | Deadline of one model request: the default of a backend's `timeout_ms`, which may be set up to the range's top; the task's remaining time bounds a request whatever the key says | 600000 ms | 10000 – 3600000 | Local inference runs at 3 to 8 tokens a second |
| LIM-M2 | Maximum completion tokens | 4096 | 256 – 65536 | Decisions are short; the bound exists for runaway output, and leaves room for a decision plus a written file ([the M4 report](./m4-report.md)) |
| LIM-M3 | Transport retries of a model request | 2 | 0–5, no key | Identical request; never a different one |
| LIM-M4 | Backend health probe timeout | 5000 ms | fixed | The probe is a model listing and up to two one-token completions ([the M4 report](./m4-report.md)); with several backends, one bound for all of them, probed at once |
| LIM-M5 | Sampling temperature of a backend (`[backends.<name>] temperature`) | 0.0 | 0.0 – 2.0 | 0 gives the most repeatable decisions the engine allows |

## Effort

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-E2 | Steps of the fitness probe's mini-task | 8 | fixed | Measured ([the M8 report](./m8-report.md), §5): twice the most steps an `acts` run used (4: a 14B on a CPU `llama-server`; 3 on Ollama) |
| LIM-E3 | Wall time of the fitness probe | 120 s | fixed | Measured ([the M8 report](./m8-report.md), §5): about 2.7 times the slowest `acts` run (43.9 s, a 14B on 8 threads of a shared CPU), and a wait a person sits through at a prompt; 120 s cut no run of the 24 |
| LIM-E4 | Steps of the `quick` level (`[effort.quick] steps`, shipped) | 22 | 1–1000 (LIM-T1's range) | Measured ([the M8 report](./m8-report.md), §3.2): the longest completed run of the measured task was 11 steps on `llama-server` and 16 on Ollama; 22 holds both. Every run of the 7B measured at 40 steps ends the same at 22: the longest, which did not complete, halted `convergence` at 21 |
| LIM-E5 | Deadline of the `quick` level (`[effort.quick] deadline`, shipped) | 10 min | LIM-T5's range | Measured ([the M8 report](./m8-report.md), §3.2): twice the slowest completed run of the 7B (247.6 s on a capped CPU), rounded up; 22 steps at the slowest step seen (21 s) is 7.7 min |

## Host tools

| ID | Parameter | Default | Range | Basis |
|---|---|---:|---|---|
| LIM-H1 | Deadline of a host tool execution | 600000 ms | 10000 – 3600000 | Builds and test suites |
| LIM-H2 | Memory of a host tool tree | 2 GiB | 256 MiB – 32 GiB, no key | Compilers |
| LIM-H3 | Processes in a host tool tree | 64 | 1–1024, no key | Fork-bomb bound |
| LIM-H4 | Captured output of a host tool, each stream | 4 MiB | fixed | Build logs; the code reads no key for it |
| LIM-H5 | Names refused directly under a declared read path (REQ-CONF-011) | LIM-W5's patterns, `credentials`, `credentials.*`, `.netrc`, `.npmrc`, `.pypirc`, `.docker/` | fixed | Registry and cloud tokens live beside toolchains (`~/.cargo/credentials.toml`) |
| LIM-H6 | Interval of the macOS tree tracker and its memory and process-count watchdogs | 100 ms | fixed | Measured on macOS ([the M6c report](./m6c-report.md), about 570 processes): one poll 0.8 ms on average, the worker 0.5 to 0.6 % of a CPU while a tool runs; the shorter, the fewer short-lived excursions missed and the more CPU |
| LIM-H7 | CPU share of a host tool tree (clause C's CPU part; `[policy.ceiling] cpu_share`, whole percent of the cores; on macOS the nice value 10) | 50 % of the cores, at least one | 1–100 % (never below one core) | Measured ([the M7b report](./m7b-report.md), §4): a task that runs `cargo test` as a host tool (fails, fixes the line, passes) takes ×1.52 at half of four cores and ×2.57 at one; all cores is no bound. On Windows the Job Object's rate is a share of the whole machine, so the runtime converts (half the cores is 5 000 on any machine) |
