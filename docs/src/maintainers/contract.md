# The contract

This page lists every part of mimlys that is a contract: what the part is, where it is defined, its version where it has one, and whether semantic versioning covers it. It is the page that REQ-MAIN-001 and REQ-MAIN-002 and [external design §22](./external-design.md) name (RFC 019, decision 7). It lists the program's contract only: the Rust crates' items are not on it.

A part is **covered** when a change to it that a user or a script can see is announced in the changelog and raises its version, as §22 says. A part is **not covered** when only two processes of one release ever exchange it; the reason is in its row.

A test (`crates/mimlys/tests/contract_page.rs`) reads this page. It fails when a version constant of the code is missing from it, or is given another value here. The value of each version is the one in the code, in the form `` `NAME` = N ``.

## The parts

| Part | What it is | Defined in | Version | Covered |
|---|---|---|---|---|
| Commands, flags and exit codes | The `mimlys` command line: every command and flag, and the exit codes 0 (success), 1 (a runtime or configuration error) and 2 (a usage error) | [External design §19.2](./external-design.md), [Command line](../reference/cli.md) | none | covered |
| Each command's `--json` document | The one value a command prints with `--json`, field by field | [Command line](../reference/cli.md), the table "JSON output" | none | covered. **Undefined or contradicting, see Question 2:** the table has two rows for `task list` that give different fields |
| The error object | `{"error": {"kind", "message", "detail"}}`: its kinds (`invalid_request`, `not_found`, `state`, `denied`, `conflict`, `unavailable`, `interrupted`, `internal`) and the keys of `detail` (`paths`, `holder_pid`, `with`, `component`, `reason`, `state`, `pending`, `approval_id`, `plan_version`, `request`, ...) | [External design §18](./external-design.md), [Command line](../reference/cli.md), the row "any error" | none | covered: the kind and the keys of `detail`. A message's wording is not |
| Events | The events a task's history holds, their fields and the words of the fields that hold a vocabulary | [External design §17.1](./external-design.md) | `EVENT_SCHEMA_VERSION` = 2 | covered |
| Task states, wait kinds and reasons | The nine task states and their transitions, the wait kinds of `waiting_user`, and the halt reasons | [External design §5](./external-design.md) (§5.1, §5.2) | none of its own: a task's record carries it | covered |
| The decision schema | The model's decision object, the validation order and the rejection vocabulary (codes and reasons) | [External design §6](./external-design.md) (§6.2 to §6.4) | `DECISION_SCHEMA_VERSION` = 1 | covered |
| The tools the model is offered | The built-in tools, their arguments and effects, and the tools of an MCP server | [External design §11](./external-design.md) (§11.1), [Decisions, tools and observations](../reference/decisions-and-tools.md) | none of its own | covered |
| The action, execution and observation schemas | The records of an action, one execution of it and what it observed; the terminations and the failure causes | [External design §7](./external-design.md) (§7.3 to §7.5), [§8](./external-design.md) | `ACTION_SCHEMA_VERSION` = 2 | covered |
| The configuration | The TOML file: its keys, values and defaults | [External design §19.1](./external-design.md), [Configuration](../reference/configuration.md) | `CONFIG_VERSION` = 2 (`config_version`; 1 is no longer read, from 0.16) | covered |
| The environment variables mimlys reads | `MIMLYS_CONFIG` (the configuration file), the `env:NAME` references of the configuration (a secret is read from the variable it names), and `XDG_RUNTIME_DIR` (where the registry is, on Linux) | [External design §19.1](./external-design.md), [Configuration](../reference/configuration.md), [External design §19.3](./external-design.md) | none | covered. **Undefined or contradicting, see Question 1:** the environment variable `MIMLYS_WORKER_BIN` is read by `mimlys` in every build and is defined in no section or page |
| The data directory's place | Where the data directory is: `runtime.data_dir`, else the platform's default, and the layout under it | [External design §14.1](./external-design.md), [Configuration](../reference/configuration.md), [Storage](../reference/storage.md) | none | covered |
| The store | The SQLite store: its tables and the records they hold | [External design §16](./external-design.md), [Storage](../reference/storage.md) | `SCHEMA_VERSION` = 4 (the store), `RECORD_VERSION` = 1 (each record it holds) | covered |
| The daemon's hello | The three frames that open a connection to the daemon, fixed for every version: how two versions of mimlys recognise each other | [External design §19.5](./external-design.md) | `HELLO_VERSION` = 1 | covered |
| The daemon's frames after the hello | The requests and answers of a connection once it is accepted | [External design §19.5](./external-design.md) | `FRAME_VERSION` = 1 | not covered: a client and a daemon of another runtime version refuse each other at the hello, so only two processes of one release exchange these frames |
| The registry's entries | The files of the registry of running runtimes (a slot, a gate, a waiting runtime) | [External design §19.3](./external-design.md) | `ENTRY_VERSION` = 1 | covered: runtimes of different releases read each other's entries |
| A daemon's entry | The file that records a running daemon in the registry | [External design §19.5](./external-design.md) | `DAEMON_ENTRY_VERSION` = 1 | covered: as the registry's entries |
| The fitness probe's record | `probe-results.json` in the data directory: one entry per backend, the latest | [Configuration](../reference/configuration.md) ("Is this model appropriate?"), [External design §19.2](./external-design.md) (`model probe`), [§19.4](./external-design.md) | `VERSION` = 1 (`probe_results::VERSION`) | covered |
| The worker protocol | The frames between the runtime and its worker process, on the worker's standard input and output | [External design §13.1](./external-design.md) | `PROTOCOL_VERSION` = 2 | not covered: the runtime starts the worker that stands beside its own executable, so only two processes of one release exchange these frames |

## What is not on this page

- The Rust items of the six crates are not part of this page. Which of them are covered is the compatibility policy's (RFC 019, decision 8).
- The policy itself (what is a minor change, what is not covered, how long a version stays readable) is added to this page with the policy.
