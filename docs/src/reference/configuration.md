# Configuration

mimlys reads one TOML 1.0 file (what TOML 1.1 adds is refused). This page shows the whole file annotated, says where it
is and what rules it follows, and then goes through each section of it: a table of its
keys (type, default, meaning, range), and a short guide where a section needs one.

A default or a range that has an id is a value of the
[limits register][limits]; the id follows the value, linked.

## The file, annotated

Every key that has a default is shown with it. The sections for a host tool, an MCP server and an
interpreter, and the fake backend's `script`, are examples to adapt, not defaults: copied as they are, the
server needs `BRAVE_API_KEY` set, and the interpreter section points at a file that does not exist. A key you
leave out has the default.

```toml
config_version = 2

[runtime]
data_dir = "/home/me/.local/share/mimlys"   # platform default when absent
admission_slots = 2             # 1–16: executions of yours at once across all runtimes; beyond it an execution waits
daemon_idle = "30m"             # 1m–7d or "never": an idle daemon (no client, no task running, queued or waiting for you) exits after this
serve = "manual"                # "manual" (default) or "on_demand": the first command that finds no daemon starts one and goes through it

[backends.default]              # the backend a task runs on; more entries: see Several backends
kind = "fake"                   # "fake" (scripted) or "openai_compatible" (a local model)
script = "decisions.json"       # fake backend: the decisions to return, in order
locality = "local"              # "local" only for a loopback URL; "remote" needs policy.remote_backend_allowed and a profile with external = true
decision_transport = "auto"     # auto | tool_calls | envelope; auto is resolved at the probe and shown by `status`
structured_output = "auto"      # auto | schema | none; the envelope transport only; resolved at the probe and shown by `status`
timeout_ms = 600000             # 10000–3600000: the deadline of one model request
max_in_flight = 1               # 1–16: model requests of yours in flight to this URL at once across all runtimes; entries on one URL must agree
max_tokens = 4096               # 256–65536
context_chars = 32000           # 4000–1000000; `mimlys metrics` shows chars per prompt token
temperature = 0.0               # 0.0–2.0; 0 for the most repeatable decisions the engine allows
# url = "http://127.0.0.1:8080/v1"     openai_compatible only
# model = "…"
# api_key = "env:MIMLYS_BACKEND_KEY"   by reference only; at least 8 characters, redacted everywhere

# [backends.small]              # another backend: one section each, the same keys
# kind = "openai_compatible"
# url = "http://127.0.0.1:11434/v1"
# model = "qwen2.5:3b-instruct"

# [effort.quick]                # an effort level: an overlay of five keys; see Effort levels
#                               # shipped: steps = 22, deadline = "10m"; a key here replaces it
# backend = "small"             # a name from [backends]; every level local, or every level on one remote endpoint
# steps = 20                    # 1–1000, within the ceiling's max_steps
# deadline = "30m"              # 1m to 24h
# context_chars = 16000         # 4000–1000000, at most the backend's
# recent_steps = 4              # 1–50: the steps kept whole when the context is compressed
# [effort.standard]             # ships with no keys: the budgets of the profile, on `default`
# [effort.deep]                 # ships with no keys: refused when chosen until it is configured
# backend = "large"

[policy]
default_profile = "workspace"
remote_backend_allowed = false
# accept_best_effort = ["K"]    accept a mandatory clause this machine enforces only best-effort; shown in status and approvals

[policy.ceiling]                # what any task may be granted at most
tools = ["read_file", "write_file", "replace_in_file", "list_dir", "search_files", "delete_path", "run_script", "run_wasm"]
host_tools = []                 # a [host_tools.<name>] declaration admits its name here by itself
network_domains = []
# host_read_roots = []          reserved: refused when non-empty
# host_write_roots = []         reserved likewise
max_steps = 200                 # 1–1000
cpu_share = 50                  # 1–100: percent of the machine's cores a host tool's tree may take (at least one core)
# effort_max = "deep"           # the highest effort level any profile may allow (quick | standard | deep); absent means deep

[policy.profiles.workspace]     # overlays on a shipped profile; a new profile needs `tools`
tools = ["read_file", "write_file", "replace_in_file", "list_dir", "search_files", "delete_path", "run_script", "run_wasm"]
host_tools = []                 # declared host tools granted at creation (`host_tool` grants); never `run_host_tool` in `tools`
steps = 40                      # 1 to the ceiling's max_steps
consecutive_rejections = 3      # 1–20
consecutive_failures = 5        # 1–50
identical_decisions = 3         # 2–10
executions_per_action = 2       # 1–5
approval_tools = []             # tools that always need approval in this profile; `run_host_tool` covers every host tool
on_reject = "continue"          # continue | halt; what the approval card's [r]eject does (the card says which); [h]alt always halts
on_cancel = "rollback"          # rollback | keep: what happens to a running write action when the task is cancelled
external = false                # may the task communicate outside the host (a remote backend); false in every shipped profile
# effort_max = "standard"       # the highest effort level this profile allows, at most the ceiling's

[policy.exclusions]
materialize = [".git/", ".hg/", ".svn/", "target/", "node_modules/"]
secrets = [".env", ".env.*", "*.pem", "*.key", "id_*", ".ssh/", ".aws/", ".gnupg/"]

[policy.recovery]
auto_resume = false             # return a cleanly recovered task to running (honoured at a daemon's start only)

[host_tools.cargo_test]         # a declared host tool; see Host tools
command = "~/.cargo/bin/cargo"  # absolute, or a name resolved in the read paths that are a bin directory or hold one, never the inherited PATH
args = ["test", "--offline"]    # fixed; host tools run offline
allowed_args = ["--lib"]        # literals the model may add
arg_pattern = "[A-Za-z0-9_:]+"  # what any other added argument must match (a test name)
max_args = 2
effect = "workspace_write"      # the tool writes only inside the workspace (reversible); `external_read` exactly when network = true
timeout_ms = 600000             # 10000–3600000
read_paths = ["~/.cargo/bin", "~/.rustup"]   # the toolchain; the only paths outside the system's the tool can read
env = { RUSTUP_HOME = "~/.rustup", RUSTUP_TOOLCHAIN = "stable" }
# env_allow = ["RUSTFLAGS"]     copied from mimlys's environment
# allow_paths = true            admit arguments that name paths outside the workspace; no argument may otherwise, whatever arg_pattern admits
# network = true                the dependency step: the effect must then be `external_read` (and only then); approval where the profile asks

[servers.rypsok]                # an MCP server as a child process; see External tools
command = "rypsok"
args = ["serve", "--config", "/home/you/.config/mimlys/rypsok.toml"]   # a file you own; see External tools
env_allow = ["PATH"]            # copied from mimlys's environment; nothing else is inherited
env_secrets = { BRAVE_API_KEY = "env:BRAVE_API_KEY" }   # by reference, at least 8 characters, redacted everywhere
startup_ms = 15000              # 1000–120000: the server's start and a whole listing of its tools
shutdown_ms = 5000              # 500–30000: the time to end by itself after its input closes, before it is killed with its group; `check` warns below 1000
# max_call_ms = 11000           # 1000–600000: the server's declared maximum call time; no tool deadline falls below it
[servers.rypsok.tools.web_search]   # a declaration admits the tool to the ceiling
effect = "external_read"        # external_read | external_write; an undeclared tool is external_write
idempotent = true
timeout_ms = 10000              # 1000–600000; 60000 when absent
[servers.rypsok.tools.web_fetch]
effect = "external_read"
idempotent = true
destination_arguments = ["url"] # checked against the task's network grants before every call
timeout_ms = 15000

[interpreters.javascript]       # optional: the shipped build applies without this section
module = "/path/to/qjs-wasi.wasm"   # default: <data_dir>/interpreters/<sha256>.wasm
sha256 = "42a732a6…"            # must match the file; a mismatch is never loaded
# script_name = "main.js"       # the file the source is written to under /tmp; main.<language> when absent

[sandbox]                       # the guards of run_script and run_wasm
fuel = 10000000000              # 1000000–1000000000000
deadline_ms = 30000             # 1000–600000
memory_mib = 256                # 16–4096
output_bytes = 1048576          # 64 KiB – 16 MiB

[workspace]
max_bytes = 1073741824          # 64 MiB – 64 GiB
max_files = 200000              # at least 1
# retention_days does not exist: nothing expires; `mimlys task delete` removes a task

[logging]
level = "info"                  # error | warn | info | debug | trace
debug_prompts = false           # true logs requests and replies (redacted) at any level, and warns at start
```

## Where the file is

mimlys looks for the file in this order:

1. `--config FILE`;
2. the `MIMLYS_CONFIG` environment variable (an empty one counts as unset);
3. `config.toml` in the platform's configuration directory, when it is there.

| Platform | The configuration directory |
|---|---|
| Linux | `$XDG_CONFIG_HOME/mimlys` when that variable is set, else `~/.config/mimlys` |
| macOS | `~/Library/Application Support/mimlys` |
| Windows | `%APPDATA%\mimlys`, as the system resolves it: no variable decides |

Without a file, mimlys runs with the built-in defaults: the `fake` backend and the
`workspace` profile. `check` and `status` then say
`configuration: built-in defaults (no file at <path>)`, naming the path they looked at, and a
command that needs a model names it too, with the step that gives it one. A `--config` or
`MIMLYS_CONFIG` file that cannot be read is an error naming it.

`~` means your home folder (`HOME`; on Windows, the system's) in the values of a
`[host_tools.<name>]`: `command`, `read_paths` and the values of `env`. It means the same in the
paths of `toolchain grant` and `toolchain revoke`. Nowhere else in the file is `~` expanded, and only as `~` or
`~/…`: on Windows write `~/`, not `~\`.

Every other path is used as written: a relative one is read from the folder you run mimlys in (an MCP server's
arguments from the data directory, its working directory). A relative `data_dir` therefore gives a different
store in each folder, and a daemon keeps the folder it started in. Write absolute paths.

## Rules of the file

- **`config_version = 2` is required.** A file with `config_version = 1` is refused, whatever else
  it holds, with one message: `config_version = 1 is no longer read: set config_version = 2 and
  rename [backend] to [backends.default]` (`invalid_request`, exit code 1; `status` says
  `configuration_invalid`). To move a file, make those two edits. `[backend]` under
  `config_version = 2` is refused too, naming the form it needs. Messages name keys in the
  version-2 form (`backends.default.timeout_ms`).
- **An unknown key anywhere stops the process at startup**, with exit code 1, and names the key.
- **Secrets are references**, `env:NAME` or `file:PATH`; an inline value is refused. Each is read
  when the file is loaded. A variable that is not set, a file that cannot be read, or a value of
  fewer than 8 characters stops the whole configuration, for every command, `check` and `status`
  included, whether or not the backend or the server that names it is used.
- **Every default is a value of the [limits register][limits].** A value outside its range is
  refused, with the range in the message.
- **A duration** is written as `--deadline` is: a number and `s`, `m`, `h` or `d` (`30s`, `15m`,
  `2h`, `1d`); a bare number is minutes.
- **A change applies from the next start.** `mimlys check` validates the file and prints it
  with each default filled in, except the profiles, the ceiling and the exclusion lists of `[policy]`, which it
  prints as you wrote them: the shipped ones are not shown. A daemon keeps the file it read, and `status` says when it differs; see
  [Running mimlys as a daemon](../running-as-a-daemon.md).
- **The data directory** is private to you: mode 0700 on Unix, and on Windows an access list that grants your
  account full control and nobody else, set in the call that creates it. It is brought back to that at every
  start, and on Windows a directory that another account owns is refused; see [Storage](./storage.md).

## Runtime

`[runtime]` is where your data lives and how runtimes share the machine.

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `data_dir` | path | the platform's default | The data directory: the store, the workspaces and what else mimlys keeps ([Storage](./storage.md)). | |
| `admission_slots` | integer | 2 | Executions of yours that may run at once across all runtimes. Beyond it an execution waits for a slot, and `status` says so. | 1–16, [LIM-X5][limits] |
| `daemon_idle` | duration or `"never"` | `"30m"` | How long a daemon with nothing to do waits before it exits: no client, and no task running, queued or waiting for you. | 1 minute – 7 days, [LIM-O13][limits] |
| `serve` | `"manual"` or `"on_demand"` | `"manual"` | `manual`: a command that finds no daemon runs by itself. `on_demand`: the first command that finds none starts one, detached, waits for it and sends its request through it. | |

A `data_dir` inside the temporary directory is allowed, but `check` and `status` print a warning
line for it: a cleaner of temporary files can delete tasks. The temporary directory is the one
`TMPDIR` names on Unix (`/tmp` without it); on Windows, the first that `TMP`, `TEMP` and
`USERPROFILE` name, else the system's.

## Several backends

`[backends.<name>]` is a table: one section for each model you may want to run. A name is
lowercase letters, digits, `_` and `-`, at most 32 characters, starting with a letter or a digit
(`default`, `small`, `qwen-7b`).

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `kind` | `"fake"` or `"openai_compatible"` | `"fake"` | `fake` answers from a script. `openai_compatible` talks to a server with the chat-completions API. | |
| `url` | string | none | The server's address, `http` or `https`. Required by `openai_compatible`; `fake` refuses it. | |
| `model` | string | none | The name the engine lists for the model; `mimlys init` fills it in from that list. Required by `openai_compatible`; `fake` refuses it. | |
| `script` | path | none: an empty script | The decisions a `fake` backend returns, in order, from a JSON file. `openai_compatible` refuses it. | |
| `locality` | `"local"` or `"remote"` | `"local"` | Whether the model runs on this machine; checked against the URL (see [Where a backend is](#where-a-backend-is-locality)). `remote` needs `policy.remote_backend_allowed = true`. | |
| `decision_transport` | `"auto"`, `"tool_calls"` or `"envelope"` | `"auto"` | How the model's decision reaches mimlys (see [The decision transport](../model.md#the-decision-transport)). `fake` refuses `tool_calls`. | |
| `structured_output` | `"auto"`, `"schema"` or `"none"` | `"auto"` | For the `envelope` transport only: ask for the decision schema, for plain JSON mode, or for nothing. `auto` is settled at the probe, and `status` shows it. | |
| `timeout_ms` | integer, milliseconds | 600000 | The deadline of one model request, whatever the value up to the range's top; a request never outlasts the time the task has left. | 10 000 – 3 600 000, [LIM-M1][limits] |
| `max_in_flight` | integer | 1 | Model requests of yours in flight to this URL at once across all runtimes. More only for an engine that serves requests in parallel (`llama-server` with several slots). | 1–16, [LIM-O12][limits] |
| `max_tokens` | integer | 4096 | The most tokens the model may write in one answer. | 256 – 65 536, [LIM-M2][limits] |
| `context_chars` | integer, characters | 32000 | The characters of context sent in a request. `mimlys metrics` shows characters per prompt token, so you can set it from the model's window. | 4 000 – 1 000 000, [LIM-C1][limits] |
| `temperature` | float | 0.0 | The sampling temperature; 0 for the most repeatable decisions the engine allows. | 0.0 – 2.0, [LIM-M5][limits] |
| `api_key` | secret reference | none | `env:NAME` or `file:PATH`, never the value. At least 8 characters once read; redacted everywhere. `fake` refuses it. | |

```toml
config_version = 2

[backends.default]                       # the backend a task runs on
kind = "openai_compatible"
url = "http://127.0.0.1:8080/v1"
model = "qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf"

[backends.small]                         # another, on the same machine
kind = "openai_compatible"
url = "http://127.0.0.1:11434/v1"
model = "qwen2.5:3b-instruct"
```

- **A task runs on the backend named `default`.** Nothing chooses another for you, and nothing
  falls back to one. In a file without a `default`, `check` and `status` work and say that there is
  none; every command that can lead to a step stops with that line, which lists the backends that
  are configured, before anything is created, granted, revoked or run. Those commands are `run`,
  `task new`, `task resume`, `approve`, `reject`, `answer`, and `grant` and `revoke` too (a grant
  or a revocation can set a task running again). The one exception is a task at an
  [effort level](#effort-levels) whose `[effort.<level>]` names another backend: it runs on that
  one, and on no other.
- **Two entries on one URL must agree on `max_in_flight`.** The limit is counted for the URL (one
  gate for all your runtimes), so two limits for one count cannot both hold; `check` refuses the
  file and names both entries. Two URLs are one when they have the same scheme, host and port: the
  path, the case of the host and a user name do not make another. `localhost` and `127.0.0.1` are
  two URLs to mimlys, which does not resolve names.
- **Each kind has its own rules.** `fake` takes no `url`, `model` or `api_key`, and not
  `decision_transport = "tool_calls"`. `openai_compatible` needs `url` and `model` and takes no
  `script`. A `script` is read when the backend is made, not when the file is loaded.
- **`status` shows each backend:** whether it answers, whether its model is listed and in memory,
  the transport in force, the engine's context against what a request needs, and the last fitness
  probe with its date. The backends are probed at once, so `status` takes as long with three as
  with one (the probe's limit is five seconds for all of them). A backend that cannot be used as
  configured (`structured_output = "schema"` against a server that refuses a schema, a `fake`
  script that cannot be read) is said on its own line, `cannot be used: <the reason>`; the others
  are shown all the same, and `status` still ends with exit code 0. See
  [`status`](./cli.md) in the command line.
- **A backend that serves another model.** If the backend serves another model under the same
  name as before, a task goes on, and the start says both models, in a line that begins
  `notice: backend` and names the backend, the model it serves and the model the task last ran
  with. A command that follows the task says it too, once, when the first step of the new model is
  recorded (the event `task.model_changed`: the backend, the earlier model and the new one), and
  each step records the model it was decided with.

## Effort levels

A task is created at one of three levels, `quick`, `standard` or `deep`. A level is **a budget,
never a permission**: it sets how many steps a task may take, how long it may run, how much of the
history it sends, and which backend (which model) it runs on. It grants no tool, no path, no
destination and no effect, and the approvals, the confinement and the checks are the same at every
level. You choose it when you create the task, and it never changes during the task.

```toml,fragment
[backends.default]
kind = "openai_compatible"
url = "http://127.0.0.1:8080/v1"
model = "qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf"

[backends.large]                         # a larger model, on its own engine
kind = "openai_compatible"
url = "http://127.0.0.1:8081/v1"
model = "qwen2.5-14b-instruct-q4_k_m-00001-of-00003.gguf"

[effort.deep]
backend = "large"                        # `deep` is the larger model you name
```

```sh,untested=model,both-shells
mimlys run "fix the failing test" --effort deep
```

It begins with the line that says which level and which backend you got:

```text
effort    deep (you chose): steps 40, deadline 2h, backend large (qwen2.5-14b-instruct-q4_k_m-00001-of-00003.gguf)
```

A model in parts is named by its first part: Qwen's [listing of the 14B build](https://huggingface.co/Qwen/Qwen2.5-14B-Instruct-GGUF)
has three parts, `qwen2.5-14b-instruct-q4_k_m-00001-of-00003.gguf` to `-00003-of-00003.gguf`; they go
side by side, and `llama-server -m` names the first.

### The three levels

- **`quick` stops a task that wanders sooner.** It ships two keys: `steps = 22` and
  `deadline = "10m"`. The longest completed run of the measured task was 11 steps with `llama-server`
  and 16 with Ollama, so 22 holds both; the deadline is twice the slowest completed run of the 7B
  ([measured here](../maintainers/m8-report.md#32-llama-server-cpu-build-12359-7b-instruct)).
  It does **not** make a task that completes any faster: the same task takes the same requests at
  `quick` as at `standard`. To make `quick` faster, name a smaller model's backend in `[effort.quick]`.
- **`standard` ships no key.** A task at `standard` runs on `default` with the budgets of its profile.
- **`deep` is the larger model you name.** It ships no key, because only you can name your larger model,
  and `--effort deep` is **refused until `[effort.deep]` is configured**, saying what to set and creating
  nothing. More steps and more time alone would cost more and finish nothing more. A level other than
  `standard` that has no key is refused in the same way.

**A level is as good as its backend, and a backend is an engine and a model.** The same 14B file
completed the measured task on Ollama (5 of 5) and not on a CPU `llama-server` (0 of 5), and the
fitness probe said `acts` for both. The probe tells whether a model acts, never whether it finishes a
task ([Is this model appropriate?](../model.md#is-this-model-appropriate-mimlys-model-probe)).
On one consumer GPU, a level on another model pays one swap, 2.4 to 5.8 seconds, at the task's first
request; two `llama-server` processes pay none
([measured here](../maintainers/m8-report.md#4-the-swap-between-the-7b-and-the-14b)).

### The keys of a level

`[effort.<level>]` is an overlay of five keys. A key a level leaves out is the profile's (and, for the
backend and the context budget, `default`'s). A key in your file replaces the one a level ships with, key
by key.

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `backend` | string | none: `default` | A name from `[backends]`: what the level runs on. | a configured backend |
| `steps` | integer | the profile's | The step budget. | 1–1000 and at most `[policy.ceiling] max_steps`, [LIM-T1][limits]; `quick` ships 22, [LIM-E4][limits] |
| `deadline` | duration | 2 hours | The time budget, from the task's creation. | 1 minute – 24 hours, [LIM-T5][limits]; `quick` ships 10 minutes, [LIM-E5][limits] |
| `context_chars` | integer, characters | none: the backend's | The characters sent to the model at each step. Left out, the task's budget is its backend's, as it is at each step. | 4 000 – 1 000 000 and at most the backend's own, [LIM-C1][limits] |
| `recent_steps` | integer | 6 | The latest steps sent whole when the context is over its budget. | 1–50, [LIM-C3][limits] |

The order of precedence: **a flag** (`--steps`, `--deadline`) wins over the level, the level over the
profile, the profile over the register's default, and the ceiling bounds all of them. The guard
counters (consecutive rejections, failures, identical decisions, executions per action) are the
profile's alone.

### Choosing a level

- `--effort <level>` on `run` and `task new`. A name that is not one of the three is a usage error
  (exit code 2).
- Without it a task is at `standard`, or at the lower level `effort_max` allows.
- A fork takes its source's level unless you give `--effort`, with its keys read from your file when the fork is made.
- **`effort_max`**, in `[policy.ceiling]` and in each `[policy.profiles.<name>]`, is the highest level
  that profile allows (absent means `deep`); a profile's is at most the ceiling's. `--effort` above it is
  refused naming what sets it.
- The first line of `run` and `task new` says the level, who chose it, and what the task runs with.
  `mimlys status` lists the three levels with their backends and keys, and says `not configured` for a
  level that would be refused. `mimlys task show` says what a task cost: see [`task show`](./cli.md).

### What `check` refuses

Each case names the level, the key and the bound:

- a level name other than the three;
- a backend that is not configured;
- a `context_chars` above its backend's, a `steps` above the ceiling's `max_steps`, a `deadline` or a
  `recent_steps` outside its range;
- a level that sets keys but names no backend, in a file with no backend named `default`;
- levels that do not all run on local backends, or all on one remote endpoint (a level never changes where
  a task's data goes);
- an `effort_max` that is not a level, or a profile's above the ceiling's.

### What a task records

- `task.created` and the task record carry the level, who chose it (`user`, `default` or `fork`) and the
  envelope, every key resolved: what the task runs with, not what the file said.
- `context_chars` is recorded only when the level sets it. Otherwise the task's budget is its backend's
  `context_chars` **as it is at each step**, so that lowering it for an engine whose window is too small
  (the remedy `status` gives) reaches a task that overflowed too. A level's own value is bounded by the
  backend's as it is then. `task show` says which it is, with the value.
- A later change of `[effort.*]` applies to new tasks only. `resume --extend-steps` and
  `--extend-deadline` extend a task, and `task show` shows both the envelope and the extension.
- **The backend is found by its name at every start,** so a restart finds it again. If its name is not
  in your file, the start is refused naming the backend and the ones that are configured; the task stays as
  it was, and nothing moves it to another backend.
- A task found `running` whose backend is gone is halted `backend_unavailable`, its `halt_detail`
  `backend_not_configured`, naming the backend and the configured ones, with nothing sent. So is one whose
  backend is configured but cannot be made (a `fake` script that cannot be read), its `halt_detail`
  `backend_unusable` with the reason. Either halt says what to do: fix the configuration and `resume`, or fork
  the task onto another level with `task new <goal> --from-task <task> --effort <level>`.
- **A task is not created when its backend does not answer**: `run`, and `task new` without `--hold`, say the
  backend's name and the reason and create nothing, and tell you to fix `[backends.<name>]` (and
  `[effort.<level>]` only when that level's `backend` key chose the backend). `task new --hold` starts nothing
  and contacts no backend.

## Where a backend is: `locality`

`locality` says whether the model runs on this machine (`local`, the default) or elsewhere (`remote`).
mimlys **checks the declaration against the URL**, and refuses a configuration that says `local` for a server
that is not on this machine.

- `local` is allowed only for a loopback host: `localhost`, an address of `127.0.0.0/8` (`127.0.0.1`,
  `127.1.2.3`), or `::1`. The host is read as it is written in the URL, after the parse the HTTP client itself
  makes, and **never resolved**: a name that resolves to a loopback address is not loopback.
- Anything else must be `remote`, or the file does not load: the error names the backend and the host
  (`192.168.1.20`, `api.example.org`). That includes a server in your own network, `0.0.0.0` (the address a
  server listens on, not one to send to), `localhost.` with a dot at its end and `box.localhost` (other names,
  which a resolver decides), and `::ffff:127.0.0.1` (an IPv4 address in an IPv6 form: write `127.0.0.1`).
- A user name in the URL is not the host: `http://127.0.0.1@example.org/` is `example.org`. A URL that has no
  host, is not `http` or `https`, or has an IPv6 zone (`[fe80::1%eth0]`) is refused whatever is declared.
- `remote` is allowed for any host, a loopback one too: a tunnel to a machine elsewhere
  (`ssh -L 8080:gpu-box:8080`) looks loopback and is not, so you say `remote` for it. `remote` needs
  `policy.remote_backend_allowed = true`, and a task whose profile has `external = false` (every shipped
  profile) is refused a remote backend when it is created. To allow it, set both: the permission in `[policy]`
  and `external = true` in the profile.

The `fake` backend has no URL and sends nothing anywhere: there is nothing to compare its declaration with.

A `remote` backend is said wherever the backend is named: in `status`, in the task's recorded versions and in the
`runtime.started` event.

**The rule holds at every start, not only at the creation.** It is checked again whenever a task starts:
`task resume`, an approval, a rejection or an answer that sets it running again, and a task a daemon's start
recovered under [`recovery.auto_resume`](#recovery). The file is read when mimlys starts, so a task made while the
backend was local can meet it declared `remote` at its next start. It then halts `policy`, with a line that names
the backend and the profile, and nothing is sent to the backend, not even the probe. To go on, make the backend
local again, or set `external = true` in the profile (with `policy.remote_backend_allowed = true`) and resume.

The halt says which rule stopped the task, for a script as for a person: `task show --json` has `halt_detail`
beside `halt_reason`, and so does the halt's `task.state_changed` event:

```json
{"rule": "remote_backend_forbidden", "backend": "default", "profile": "workspace"}
```

A halt `policy` has two other causes: a completion check that the policy did not allow to run (`rule`
`completion_check_refused`), and a profile that is not in the file ([below](#a-task-keeps-the-profile-it-was-made-under)).
A halt `backend_unavailable` has one too (`backend_not_configured` or `backend_unusable`, above); a halt for any
other reason has none.

## A task keeps the profile it was made under

If you take that profile out of the file, a task that waits at its card or for its answer keeps waiting, and
`task show` still shows the card, with `[r]eject` and nothing of what it does.

- Every decision that would set the task running is refused before anything is recorded, `invalid_request` with
  `profile <name> is not in the policy`: `approve` (of an action and of a plan), `answer`, `reject` (including
  `--halt`) and `task resume`. The task stays as it was; put the profile back and the same command goes through.
- A task that is running anyway under a profile that is gone (a `revoke` that rejected its pending action, or a
  task a daemon's start recovered under `recovery.auto_resume` after you edited the file) is halted `policy` at
  its next step, with a line that names the profile, and nothing is sent. Its `halt_detail` is
  `{"rule": "profile_not_in_policy", "profile": "scribe"}`. `resume` it once the profile is back.

## A task under a profile that you edited

A task is made under a profile by its name, and the profile is read from the file at each step. If you edit the
profile, or the ceiling, while a task is paused, halted or waiting, the task follows the file as it is when it
starts again: a tool you added to `approval_tools` asks from its next call, and a tool you took out is no longer
offered. A ceiling you lowered applies at the next step, and takes away what is above it, in the audit.

mimlys says so. A task records the policy it was made under, and when it starts again under another one,
`task resume`, `status` and the start that sets a recovered task running print one line, in the text and not in the
JSON:

```text
task t-3 began under another configuration; it now follows the configuration as it is, under the profile "workspace"
```

A task that began under the policy you have now, or a configuration you did not edit, gets no line.

## A redirect is never followed

A backend that answers a request with a redirect (`301`, `302`, `303`, `307` or `308`) is treated as a backend
that did not answer. mimlys does not go to the address it names, so a `local` engine cannot pass a task's
content, or your key, to another host.

- The request fails like an unreachable backend, **naming the host the redirect points to** (never the whole
  address, which can carry a password), and is retried as for any failed request. Then the task halts
  `backend_unavailable`.
- `status` shows the backend `unreachable`, with the host on its line.
- If your `url` is an address that redirects (a proxy, a load balancer, a URL that moved), write the address it
  leads to.

## A local model

The engines, the model that was measured, the context an engine needs and the Modelfile for Ollama are on
[Your model](../model.md#a-local-model).

### The decision transport

How the model's decision reaches mimlys (`decision_transport`, with `structured_output` for the `envelope`
transport) is on [Your model](../model.md#the-decision-transport).

### Is this model appropriate? `mimlys model probe`

What `mimlys model probe` measures, its classes and what it records are on
[Your model](../model.md#is-this-model-appropriate-mimlys-model-probe).

## Policy

`[policy]` holds what you allow: which profile a task gets by default, whether a remote backend may be used,
and the ceiling that bounds every task.

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `default_profile` | string | `"workspace"` | The profile a task gets when it names none; it must name a profile. | |
| `remote_backend_allowed` | bool | `false` | Whether a backend may be `remote` (see [Where a backend is](#where-a-backend-is-locality)). | |
| `accept_best_effort` | list of letters | `[]` | Mandatory confinement clauses that this machine enforces only best-effort, and that you accept: `F`, `N`, `E`, `K` or `P`, as in `["K"]`. Shown in `status` and in approvals. `M` and `C` are refused here: they may be best-effort already. | |

See [Host tools](./host-tools.md), under "What you may accept", for what each clause is.

### The ceiling

`[policy.ceiling]` is what any task may be granted at most: the administrator's one bound on the grant kinds,
roots, domains, tools and budgets. A profile is the set a task starts with, within it. A grant beyond the ceiling
is refused with `denied`, whoever requests it, and a profile cannot list a tool outside it. Of the budgets, the
ceiling bounds the step budget (`max_steps`), the CPU share of a host tool's tree (`cpu_share`) and the highest
effort level (`effort_max`).

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `tools` | list of strings | the eight built-in tools | The tools a `tool` grant may name. Every declared external tool is admitted by its declaration. `run_host_tool` is never written here. | |
| `host_tools` | list of strings | `[]` | The host tools a `host_tool` grant may name. A `[host_tools.<name>]` declaration admits its name by itself. | |
| `network_domains` | list of strings | `[]` | The domains a `network` grant may name: exact, or with a `*.` prefix. | |
| `host_read_roots`, `host_write_roots` | list of strings | `[]` | Reserved: they must stay empty (see below). | empty |
| `max_steps` | integer | 200 | The highest step budget any profile or level may set. | 1–1000, [LIM-T7][limits] |
| `cpu_share` | integer, percent | 50 | The share of the machine's cores a host tool's tree may take (a tree always has at least one core). The CPU part of clause C; it never changes the tier. | 1–100, [LIM-H7][limits] |
| `effort_max` | `"quick"`, `"standard"` or `"deep"` | absent: `deep` | The highest effort level any profile may allow. | |

`cpu_share` is refused outside its range at load, with the key and the range. What it does on each system, and
what to do where the system cannot enforce it, is in [Host tools](./host-tools.md), under "The CPU share".

Grants of the kinds `host_read` and `host_write` are reserved: no tool reads or writes a host path through them,
so `mimlys grant` refuses them and the two roots are refused when non-empty, each with the reason.

### Exclusions

`[policy.exclusions]` lists the patterns that are left out of the copy of your project, out of reading and out
of promotion. A pattern ending in `/` is a directory and everything below it, at any depth; `*.ext` and plain
names match at any depth. A pattern that does not compile is refused.

A list that you write **replaces** the shipped list for that key; it does not add to it. `mimlys check` and the
text of `mimlys status` name each shipped pattern that your list leaves out, so that a pattern dropped by
accident is seen. A key you do not write keeps its shipped list, and no command says anything. The note is text only:
the JSON of `check` and `status` carries no field for it.

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `materialize` | list of patterns | `.git/`, `.hg/`, `.svn/`, `target/`, `node_modules/` | Left out of the workspace copy ([LIM-W4][limits]). | |
| `secrets` | list of patterns | `.env`, `.env.*`, `*.pem`, `*.key`, `id_*`, `.ssh/`, `.aws/`, `.gnupg/` | Secret files, left out in the same way ([LIM-W5][limits]). | |

### Recovery

`[policy.recovery]` says what a start does with a task it finds left `running` (a process that was killed
while a step ran) and recovers cleanly.

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `auto_resume` | bool | `false` | `true` returns a cleanly recovered task to `running` and drives it. `false` halts it `recovered`, and you `resume` it. | |

**The option is honoured at a daemon's start only.** A daemon drives the task it set running; a command that
runs by itself has nothing to drive it, so its recovery halts the task `recovered`, as with `auto_resume = false`,
whatever the file says, and you resume it as any recovered task. What a daemon does with the tasks it recovers is
in [Running mimlys as a daemon](../running-as-a-daemon.md).

## Profiles

A profile is a named set of defaults within the ceiling. The three shipped profiles are `read_only` (the three
reading tools), `workspace` (the eight built-in tools) and `project` (the same eight tools: the two are alike). Promotion is your command under every profile, so
no profile decides it. None of them permits external communication (`external = false`) and none grants a host tool.

A profile section with the name of a shipped profile changes only the keys it names. A new profile must list its
`tools`; every tool and every `approval_tools` entry must be in `policy.ceiling.tools` (`run_host_tool` in
`approval_tools` is the one exception), and every `host_tools` entry must be in the ceiling's `host_tools`, to which each declaration adds its name (a
name with no declaration gives a grant that offers nothing). A profile
section has the keys below; a new profile has the default shown for each key it leaves out.

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `tools` | list of strings | the shipped profile's; required for a new one | The tools granted at creation. `run_host_tool` is never listed. | within the ceiling's `tools` |
| `host_tools` | list of strings | `[]` | The declared host tools granted at creation (`host_tool` grants). | within the ceiling's `host_tools` |
| `steps` | integer | 40 | The step budget. | 1 to the ceiling's `max_steps`, [LIM-T1][limits] |
| `consecutive_rejections` | integer | 3 | Rejected decisions in a row before the task halts. | 1–20, [LIM-T2][limits] |
| `consecutive_failures` | integer | 5 | Failed actions in a row before the task halts. | 1–50, [LIM-T6][limits] |
| `identical_decisions` | integer | 3 | The same decision again and again before the task halts. | 2–10, [LIM-T4][limits] |
| `executions_per_action` | integer | 2 | One plus the runtime's retries of an action. | 1–5, [LIM-T3][limits] |
| `approval_tools` | list of strings | `[]` | Tools that always need approval in this profile. `run_host_tool` covers every host tool. | within the ceiling's `tools` |
| `on_reject` | `"continue"` or `"halt"` | `"continue"` | What the approval card's `[r]eject` does (the card says which). `[h]alt` always halts. | |
| `on_cancel` | `"rollback"` or `"keep"` | `"rollback"` | What happens to a running write action when the task is cancelled: restore the snapshot taken before it, or keep the partial state and say so. | |
| `promote` | bool | | Retired: it has no effect, and `check` says so when it is set. `promote` is your command under every profile: it is always shown and always asked, and no profile decides whether you may use it. | |
| `external` | bool | `false` | Whether the task may communicate outside the host: it is what lets a task use a remote backend. | |
| `effort_max` | `"quick"`, `"standard"` or `"deep"` | the ceiling's | The highest effort level this profile allows. | at most the ceiling's |

## Host tools

Every `[host_tools.<name>]` section declares a program the model may run through `run_host_tool`, under the
confinement of this machine and never otherwise; the [Host tools](./host-tools.md) chapter walks through
`cargo test`. A name is lowercase letters, digits and `_`, starting with a letter. The declaration is what admits
the name to the ceiling. One grant does the rest: a task with a `host_tool:<name>` grant sees `run_host_tool` for
that tool (`--grant host_tool:cargo_test`, or `host_tools = ["cargo_test"]` in a profile, for every task created
under it).

`approval_tools` may name `run_host_tool` to ask you before any host tool runs. A host tool writes only inside its
task's workspace and temporary directory. `mimlys status` shows the tier and every clause with the primitive that holds it;
`mimlys toolchain list` shows the read set the worker runs under.

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `command` | string | required | The program: an absolute path, or a name resolved in the read paths that are a `bin` directory or hold one, never in the inherited `PATH`. A `.cmd` or `.bat` file is refused: no shell is involved. | |
| `args` | list of strings | `[]` | Fixed arguments, always passed first. Host tools run offline. | |
| `allowed_args` | list of strings | `[]` | Literals the model may add. | |
| `arg_pattern` | regular expression | none | What any other added argument must match, as a whole (a test name). | |
| `max_args` | integer | 0 | How many arguments the model may add. It must be above 0 when `allowed_args` or `arg_pattern` is set. | |
| `effect` | `"workspace_write"` or `"external_read"` | required | `workspace_write`: the tool writes only inside its task's workspace and temporary directory, and a snapshot makes it reversible. `external_read` exactly when `network = true`. | |
| `timeout_ms` | integer, milliseconds | 600000 | The deadline of one run. | 10 000 – 3 600 000, [LIM-H1][limits] |
| `read_paths` | list of strings | `[]` | The toolchain: the only paths outside the system's that the tool can read (see below). | |
| `env` | table of strings | `{}` | Fixed environment variables. | |
| `env_allow` | list of strings | `[]` | Variables copied from mimlys's environment. | |
| `allow_paths` | bool | `false` | Admit arguments that name a path outside the workspace: a `..` component, or a start with `/`, `\`, `~` or a drive such as `C:`. No argument may otherwise, whatever `arg_pattern` admits. `check` and `status` show it. | |
| `network` | bool | `false` | `true` makes this the dependency step: the effect must then be `external_read`, and only then. Approval where the profile asks; destinations are unbounded. | |

A `read_paths` entry that is refused at load names the narrower path to declare. Refused are a filesystem
root, your home folder or a folder above it, a folder that directly holds a credentials file (`~/.cargo` holds
`credentials.toml`), the data directory, a path inside it and a path that covers it. Without `allow_paths`, an
`allowed_args` literal that names a path outside the workspace (as `allow_paths` says), or an `arg_pattern` that
contains `/` or `\.`, is refused at load as well.

`cpu_share` ([Policy](#the-ceiling)) is the host tools' CPU share.

## External tools

Every `[servers.<name>]` section is an MCP server mimlys starts as a child process when a task first needs it.
A name is lowercase letters, digits and `_`, starting with a letter. Its tools appear as `<name>.<tool>`; the
[External tools](./external-tools.md) chapter walks through rypsok. Declaring a tool under
`[servers.<name>.tools.<tool>]` is what admits it to the ceiling: a profile may then list it, or a task may be
granted it. `mimlys check` prints every admitted external tool with the declaration that admits it, and warns
about a tool named in `policy.ceiling.tools` without a declaration, because such a tool runs as `external_write`,
not idempotent, with approval required. A server is a program of yours and is not confined: it runs with your
rights ([What mimlys may do](../what-mimlys-may-do.md#tool-servers-run-with-your-rights)).

`[servers.<name>]`:

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `command` | string | required | The program. | |
| `args` | list of strings | `[]` | Its arguments. | |
| `env_allow` | list of strings | `[]` | Variables copied from mimlys's environment; nothing else is inherited. | |
| `env_secrets` | table of secret references | `{}` | Secrets placed in the server's environment, by reference (`env:NAME` or `file:PATH`); at least 8 characters, redacted everywhere. | |
| `startup_ms` | integer, milliseconds | 15000 | The time the server's start, and a whole listing of its tools, are given. | 1 000 – 120 000, [LIM-O6][limits] |
| `shutdown_ms` | integer, milliseconds | 5000 | The time the server has to end by itself after its input closes, before it is killed with its group. `check` warns below 1000. | 500 – 30 000, [LIM-O16][limits] |
| `max_call_ms` | integer, milliseconds | none | The server's declared maximum call time; no tool deadline falls below it. | 1 000 – 600 000, [LIM-O5][limits] |

`[servers.<name>.tools.<tool>]`:

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `effect` | `"external_read"` or `"external_write"` | required | What the tool does. An undeclared tool is `external_write`. | |
| `idempotent` | bool | `false` | Whether a repeat has the same result. | |
| `destination_arguments` | list of strings | `[]` | The parameters that hold destination URLs; each is checked against the task's network grants before every call. | |
| `timeout_ms` | integer, milliseconds | 60000 | The deadline of one call (never below the server's `max_call_ms`). | 1 000 – 600 000, [LIM-O5][limits] |

## Interpreters

`run_script` runs a language only when an interpreter module for it is configured and installed. mimlys ships
one pinned build per language it knows (`javascript`: QuickJS-NG v0.17.0 as a wasip1 module).

- `mimlys interpreters install <language>` downloads it, verifies the SHA-256 the binary carries and stores it
  under `<data_dir>/interpreters/`.
- One download is given two minutes. A transient failure (no connection, a timeout, HTTP 429 or 5xx) is retried
  three times, after 1, 2 and 4 seconds, with one `info` line each; any other answer (a 404, say) is not retried.
- When the download still fails, the error is `unavailable` (`component: "download"`), and it names the URL, the
  last status and the remedy: obtain the artifact another way and run
  `mimlys interpreters install <language> --from FILE`, which verifies the same hash.
- **Proxies.** `mimlys interpreters install` honours the system's proxy variables (`HTTPS_PROXY`, `HTTP_PROXY`,
  `ALL_PROXY`, `NO_PROXY`), since the artifact comes from the internet. Requests to a model backend never go
  through a proxy.

`[interpreters.<language>]` overrides the path or the hash of a shipped language, or adds a language mimlys does
not ship (which needs both `module` and `sha256`):

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `module` | path | `<data_dir>/interpreters/<sha256>.wasm` | Where the module is. Required for a language mimlys does not ship. | |
| `sha256` | string | the pinned hash | The module's hash. The worker refuses a module whose hash is not this one, and `status` says so. Required for a language mimlys does not ship. | 64 hexadecimal characters; checked at load for an added language; for a shipped one a wrong value is refused when the module is loaded, and `status` says so |
| `script_name` | string | `main.js` for `javascript`, else `main.<language>` | The file the source is written to under `/tmp` in the sandbox. | |

A module is admitted to the confinement as **the file it is**, never as the folder that holds it: a module kept in
`~/Downloads` does not make `~/Downloads` readable to the worker or to a host tool. The same holds for the worker
binary, so a host tool installed beside mimlys declares its directory in its own `read_paths` (see
[Host tools](./host-tools.md)).

## Sandbox and workspace

`[sandbox]` holds the guards of one `run_script` or `run_wasm` execution.

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `fuel` | integer | 10 000 000 000 | The computation an execution may use. | 1 000 000 – 1 000 000 000 000, [LIM-S1][limits] |
| `deadline_ms` | integer, milliseconds | 30000 | The deadline of one execution. | 1 000 – 600 000, [LIM-S2][limits] |
| `memory_mib` | integer, MiB | 256 | The memory of one instance. | 16 – 4 096, [LIM-S3][limits] |
| `output_bytes` | integer, bytes | 1 048 576 | What is captured of standard output and of standard error, each. | 64 KiB – 16 MiB, [LIM-S4][limits] |

`[workspace]` bounds a task's private copy of your project.

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `max_bytes` | integer, bytes | 1 073 741 824 | The size of a workspace (best effort). | 64 MiB – 64 GiB, [LIM-W1][limits] |
| `max_files` | integer | 200000 | The files in a workspace. | at least 1, [LIM-W2][limits] |

There is no `retention_days`: nothing expires, and `mimlys task delete` removes a task. A file that sets it is
refused, with that message.

## Logs

`[logging]` decides what mimlys writes to its log.

| Key | Type | Default | What it means | Range |
|---|---|---|---|---|
| `level` | string | `"info"` | What is logged. | `error`, `warn`, `info`, `debug` or `trace` |
| `debug_prompts` | bool | `false` | `true` also logs each request's messages and each model reply, whatever `level` is, and warns at start. | |

- **Where.** The log is one JSON object per line on standard error, with `timestamp`, `level` and `fields` (the
  message and its values). A daemon has no standard error: it writes the same lines, redacted in the same way, to
  `logs/daemon.log` in the data directory, rotated at 10 MiB with five copies kept
  ([LIM-O20 and LIM-O21][limits]).
- **A step's ids.** A line written while a task's step runs carries that step's ids in `span`: `task_id`,
  `step_id` and, once the step has an action, `action_id`. A line written outside a step (at start, say) has no
  `span`.
- **Redaction.** Every line passes through the redactor: the backend key and every `env:` secret never appear.
- **Prompts.** With the option off, nothing of a prompt, a file or a reply is written, at any level. With
  `debug_prompts = true`, each model request's messages and each model reply are written as lines of their own
  (`model request message` and `model reply`), at any level: the switch is the request. The option warns at
  start, because the goal, file content and the model's output are then in the log.

[limits]: ../maintainers/limits-and-defaults.md
