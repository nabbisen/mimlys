# The contract

This page lists every part of mimlys that is a contract: what the part is, where it is defined, its version where it has one, and whether semantic versioning covers it.
It is the page that REQ-MAIN-001 and REQ-MAIN-002 and [external design §22](./external-design.md) name (RFC 019, decision 7).
It lists the program's contract: the Rust items of the six crates are on it in one row, as not covered.

**Frozen at 0.16.0.** Neither 0.17.0 nor 0.17.1 changes a part this page covers.
A defect is fixed in a patch of the latest release; a fix that must change a covered part comes only in a minor release, and is announced in the changelog.

A part is **covered** when a change to it that a user or a script can see is announced in the changelog and raises its version, as §22 says.
A part is **not covered** when only two processes of one release ever exchange it, or when it is the program's own parts (the Rust items of its crates); the reason is in its row.

A test (`crates/mimlys/tests/contract_page.rs`) reads this page.
It fails when a version constant of the code is missing from it, or is given another value here.
The value of each version is the one in the code, in the form `` `NAME` = N ``.

## The parts

| Part | What it is | Defined in | Version | Covered |
|---|---|---|---|---|
| Commands, flags and exit codes | The `mimlys` command line: every command and flag, and the exit codes 0 (success), 1 (a runtime or configuration error) and 2 (a usage error). A defect of mimlys's own ends the process with 101, or is aborted (by `SIGABRT` on Linux and macOS) when its ending is held up for more than five seconds; neither is covered | [External design §19.2](./external-design.md), [Command line](../reference/cli.md) | none | covered |
| Each command's `--json` document | The one value a command prints with `--json`, field by field | [Command line](../reference/cli.md), the table "JSON output" | none | covered: the table gives each command one row, and a test holds it |
| The error object | `{"error": {"kind", "message", "detail"}}`: its kinds (`invalid_request`, `not_found`, `state`, `denied`, `conflict`, `unavailable`, `interrupted`, `internal`) and the keys of `detail` (`paths`, `holder_pid`, `with`, `component`, `reason`, `state`, `pending`, `approval_id`, `plan_version`, `request`, ...) | [External design §18](./external-design.md), [Command line](../reference/cli.md), the row "any error" | none | covered: the kind and the keys of `detail`. A message's wording is not |
| Events | The events a task's history holds, their fields and the words of the fields that hold a vocabulary | [External design §17.1](./external-design.md) | `EVENT_SCHEMA_VERSION` = 2 | covered |
| Task states, wait kinds and reasons | The nine task states and their transitions, the wait kinds of `waiting_user`, and the halt reasons | [External design §5](./external-design.md) (§5.1, §5.2) | none of its own: a task's record carries it | covered |
| The decision schema | The model's decision object, the validation order and the rejection vocabulary (codes and reasons) | [External design §6](./external-design.md) (§6.2 to §6.4) | `DECISION_SCHEMA_VERSION` = 1 | covered |
| The tools the model is offered | The built-in tools, their arguments and effects, and the tools of an MCP server | [External design §11](./external-design.md) (§11.1), [Decisions, tools and observations](../reference/decisions-and-tools.md) | none of its own | covered |
| The action, execution and observation schemas | The records of an action, one execution of it and what it observed; the terminations and the failure causes | [External design §7](./external-design.md) (§7.3 to §7.5), [§8](./external-design.md) | `ACTION_SCHEMA_VERSION` = 2 | covered |
| The configuration | The TOML file: its keys, values and defaults | [External design §19.1](./external-design.md), [Configuration](../reference/configuration.md) | `CONFIG_VERSION` = 2 (`config_version`; 1 is refused) | covered |
| The environment variables | The variables a release reads and the ones it sets for a process it starts: [the list below](#the-environment-variables) | [External design §19.1](./external-design.md), [Configuration](../reference/configuration.md), [Storage](../reference/storage.md), [Host tools](../reference/host-tools.md), [External design §13](./external-design.md), [External design §19.3](./external-design.md), [External design §22](./external-design.md) | none | covered: the variables named in the list, except `MIMLYS_WORKER`. The test seams are not covered |
| The data directory's place | Where the data directory is: `runtime.data_dir`, else the platform's default, and the layout under it | [External design §14.1](./external-design.md), [Configuration](../reference/configuration.md), [Storage](../reference/storage.md) | none | covered |
| The store | The SQLite store: its tables and the records they hold | [External design §16](./external-design.md), [Storage](../reference/storage.md) | `SCHEMA_VERSION` = 4 (the store), `RECORD_VERSION` = 1 (each record it holds) | covered |
| The daemon's hello | The three frames that open a connection to the daemon, fixed for every version: how two versions of mimlys recognise each other | [External design §19.5](./external-design.md) | `HELLO_VERSION` = 1 | covered |
| The daemon's frames after the hello | The requests and answers of a connection once it is accepted | [External design §19.5](./external-design.md) | `FRAME_VERSION` = 1 | not covered: a client and a daemon of another runtime version refuse each other at the hello, so only two processes of one release exchange these frames |
| The registry's entries | The files of the registry of running runtimes (a slot, a gate, a waiting runtime) | [External design §19.3](./external-design.md) | `ENTRY_VERSION` = 1 | covered: runtimes of different releases read each other's entries |
| A daemon's entry | The file that records a running daemon in the registry | [External design §19.5](./external-design.md) | `DAEMON_ENTRY_VERSION` = 1 | covered: as the registry's entries |
| The fitness probe's record | `probe-results.json` in the data directory: one entry per backend, the latest | [Configuration](../reference/configuration.md) ("Is this model appropriate?"), [External design §19.2](./external-design.md) (`model probe`), [§19.4](./external-design.md), [Command line](../reference/cli.md) (the `model probe` row of "JSON output": the entry's fields) | `VERSION` = 1 (`probe_results::VERSION`) | covered |
| The worker protocol | The frames between the runtime and its worker process, on the worker's standard input and output | [External design §13.1](./external-design.md) | `PROTOCOL_VERSION` = 2 | not covered: the runtime starts the worker that stands beside its own executable, so only two processes of one release exchange these frames; so is the marker `MIMLYS_WORKER` (set to `1`) that the runtime puts in the worker's environment |
| The Rust items of the six crates | The public items of `mimlys`, `mimlys-core`, `mimlys-exec`, `mimlys-mcp`, `mimlys-model` and `mimlys-persist`, and their Cargo features. Every item at a crate's root is hidden from its documentation (`#[doc(hidden)]`), and each crate says that it is part of the program and not a library. The crates carry the program's version and depend on each other at exactly it | [External design §22.6](./external-design.md), [§3](./external-design.md) | the program's own (`=` between the crates) | not covered: the crates are the program's parts and not a library to depend on; a later minor release may cover a tier once someone asks for it and its shape has settled |

## The environment variables

**What a release reads:**

- `MIMLYS_CONFIG` (the configuration file)
- the variable that an `env:NAME` reference names (a secret) and each name in an `env_allow` (copied from mimlys's environment)
- `XDG_RUNTIME_DIR` (where the registry is, on Linux) and `XDG_DATA_HOME` (the data directory's place, on Linux)
- `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY`, and the same names in lowercase (`https_proxy`, `http_proxy`, `all_proxy` and `no_proxy`), read by `interpreters install`; when `REQUEST_METHOD` is set, none of them takes effect
- `NO_COLOR`, `CLICOLOR`, `CLICOLOR_FORCE`, `TERM`, `COLORTERM` and `CI` (read by the command-line parser for the colour of its help and usage text)
- `HOME` and, on Linux, `XDG_CONFIG_HOME` (the configuration file's place, the data directory's place without `XDG_DATA_HOME`, and `~` in a configuration value; on Windows the system's folders decide, not a variable)
- `USER`, else `USERNAME`, else `LOGNAME` (the account's name, recorded as an event's `os_user`: it records the account and does not authenticate it)
- on Windows `ProgramFiles` and `ProgramFiles(x86)` (directories the worker may read, with `SystemRoot`)
- the temporary directory's variables, `TMPDIR` on Unix and `TMP`, `TEMP` and `USERPROFILE` on Windows (they decide only whether a configured data directory lies inside it, which `check` and `status` warn about)

**What a release sets for a process it starts:**

- for the worker, `MIMLYS_WORKER` (set to `1`: a marker of this release's worker, passed on to no host tool and no other process; not covered, like the worker protocol) and, on Windows, `SystemRoot`, and `TEMP`, `TMP`, `USERPROFILE`, `LOCALAPPDATA` and `APPDATA`, each pointing into the `tmp` directory of the data directory
- for a host tool, `PATH`, `HOME`, `TMPDIR`, `TMP` and, on Windows, `TEMP`, `USERPROFILE`, `LOCALAPPDATA`, `APPDATA` and `SystemRoot`, then the variables of the declaration's `env`
- for an MCP server, its `env_allow` variables and its `env_secrets`
- on macOS, `PATH` for the `xcrun` that warms its cache

The variables that a library reads for us (the proxy variables and `REQUEST_METHOD`, read by the HTTP client; `XDG_DATA_HOME` and `XDG_CONFIG_HOME`, read by the library that finds the user's directories; the colour variables, read by the command-line parser's colour library) are not in our sources.
They were read from the libraries' sources at the versions the lock file holds, and a dependency update re-reads them: the test that holds the list both ways names these as read by a library.

The test seams (`MIMLYS_RUN_DIR`, `MIMLYS_PRETEND_VERSION`, `MIMLYS_WORKER_BIN` and every other variable that only a debug build, a test or an unshipped binary reads) are not covered, and a release ignores them.

## The compatibility policy

This section is [external design §22.6](./external-design.md) in a reader's words.
Where the two could disagree, §22.6 decides.

**What is covered.**
The parts that the table above marks covered, and nothing else.

**What a change is.**
The kinds below are named for what they are, each with the release it comes in.

- **A change to a covered part that is not an addition** comes only in a minor release, and is announced in the changelog under "Changed":
  - a command, flag, field, key, event, state, code or value removed or renamed, or its meaning changed;
  - a version of a covered part raised (§22 of the external design);
  - a configuration or store version that is no longer read.
- **An addition** comes in a minor release, and is announced under "Added":
  - a new command, flag, `--json` field, error kind, `detail` key, event, or value that readers may ignore;
  - a new covered part;
  - a raise of the minimum Rust version (`rust-version`);
  - a Rust tier covered, its items no longer hidden.
- **A fix** comes in a patch: it makes the program do what its pages say, and changes no covered part otherwise.

**What is not covered.**

- A message's wording.
  Its kind and the keys of its `detail` are covered.
- A limit's default, within the limit's range ([Limits and defaults](./limits-and-defaults.md)).
- A part that the table marks not covered, with its reason in its row (the worker protocol; the daemon's frames after the hello), and the test seams (the variables that only a debug build, a test or an unshipped binary reads).
- **Every Rust item of the six crates**, and their Cargo features, each of which is for tests and is never in a release.

**How long a version stays readable.**
A configuration or store version stays readable for at least one minor release after the release that brings its successor.
A release that no longer reads it is announced in the changelog, and comes only in a minor release.

**The crates.**

- The six crates carry the program's version and depend on each other at exactly that version, so that Cargo never pairs a crate with a sibling it was not tested with, `cargo install` without `--locked` included.
  Their version says which program they belong to.
  It says nothing about the compatibility of their Rust items.
- Every public item is hidden from the documentation, and each crate's documentation and crates.io description say that it is part of the program and not a library.
  A check keeps this whole ([Repository guards](./repository-guards.md)): it refuses a public item at a crate's root that is not hidden, an exported macro, and a crate without the statement.
