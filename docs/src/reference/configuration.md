# Configuration

One TOML file, found in this order: `--config FILE`, the `MIMLYS_CONFIG`
environment variable, then `config.toml` in the platform's configuration
directory (`~/.config/mimlys`, `%APPDATA%\mimlys`, `~/Library/Application
Support/mimlys`). The directory is `$XDG_CONFIG_HOME/mimlys` on Linux when
that variable is set, else under `HOME`; on macOS it is under `HOME`; on
Windows the system's `%APPDATA%` folder decides, and no variable. `HOME` is also what `~`
means in a path of the file. Without a file, mimlys runs with the built-in defaults:
the fake backend and the `workspace` profile. `check` and `status` then say
`configuration: built-in defaults (no file at <path>)`, naming the path they looked
at (on Windows the `%APPDATA%` path as the system resolves it), and a command that
needs a model names it too, with the step that gives it one.

Rules (REQ-CFG-001 … 005):

- `config_version = 2` is required. A file with `config_version = 1` is no longer read (from
  0.16): it is refused with one message that names the two edits that convert it (see
  [Several backends](#several-backends)).
- An unknown key anywhere stops the process at startup with exit code 1 and
  names the key.
- Secrets are references, `env:NAME` or `file:PATH`; an inline value is refused.
- Every default is the value of the [limits register](../maintainers/limits-and-defaults.md);
  a value outside its range is refused with the range in the message.
- Changes apply at the next start. `mimlys check` validates the file and
  prints it resolved.
- The data directory is created owner-only (mode 0700 on Unix; on Windows a
  DACL that grants the current user full control and nobody else, set in the
  call that creates the directory), and brought back to that at every start.
  On Windows a data directory owned by another account is refused, naming the
  owner: its owner can always change who may reach it. A `runtime.data_dir` inside the
  temporary directory is allowed, but `check` and `status` print a warning
  line for it: a cleaner of temporary files can delete tasks. The temporary
  directory is the one that `TMPDIR` names on Unix (`/tmp` without it), and on Windows the
  first that `TMP`, `TEMP` and `USERPROFILE` name, else the system's.

## Reference

```toml
config_version = 2

[runtime]
data_dir = "/home/me/.local/share/mimlys"   # platform default when absent
admission_slots = 2             # LIM-X5, 1–16: executions of yours at once across all runtimes; beyond it an execution waits
daemon_idle = "30m"              # LIM-O13, 1m–7d or "never": an idle daemon (no client, no task running, queued or waiting for you) exits after this (from 0.14)
serve = "manual"                # "manual" (default) or "on_demand": the first command that finds no daemon starts one and goes through it (from 0.14; see Running mimlys as a daemon)

[backends.default]              # the backend a task runs on; more entries: see Several backends
kind = "fake"                   # "fake" (scripted) or "openai_compatible" (a local model)
script = "decisions.json"       # fake backend: the decisions to return, in order
locality = "local"              # "local" only for a loopback URL; "remote" needs policy.remote_backend_allowed and a profile with external = true
decision_transport = "auto"     # auto | tool_calls | envelope; auto is resolved at the probe and shown by `status`
structured_output = "auto"      # auto | schema | none; the envelope transport only; resolved at the probe and shown by `status`
timeout_ms = 600000             # LIM-M1, 10000–3600000
max_in_flight = 1               # LIM-O12, 1–16: model requests of yours in flight to this URL at once across all runtimes; more only for an engine that serves requests in parallel (llama-server with several slots); entries on one URL must agree
max_tokens = 4096               # LIM-M2, 256–65536
context_chars = 32000           # LIM-C1, 4000–1000000; `mimlys metrics` shows chars per prompt token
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
# steps = 20                    # LIM-T1, within the ceiling's max_steps
# deadline = "30m"              # LIM-T5, 1m to 24h
# context_chars = 16000         # LIM-C1, at most the backend's
# recent_steps = 4              # LIM-C3, 1–50: the steps kept whole when the context is compressed
# [effort.standard]             # ships with no keys: the behaviour of 0.12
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
# host_read_roots = []          reserved: no tool reads host paths through host_read grants yet; refused when non-empty
# host_write_roots = []         reserved likewise
max_steps = 200                 # LIM-T1 range
cpu_share = 50                  # LIM-H7, 1–100: percent of the machine's cores a host tool's tree may take (at least one core)
# effort_max = "deep"           # the highest effort level any profile may allow (quick | standard | deep); absent means deep

[policy.profiles.workspace]     # overlays on a shipped profile; a new profile needs `tools`
tools = ["read_file", "write_file", "replace_in_file", "list_dir", "search_files", "delete_path", "run_script", "run_wasm"]
host_tools = []                 # declared host tools granted at creation (`host_tool` grants); never `run_host_tool` in `tools`
steps = 40                      # LIM-T1
consecutive_rejections = 3      # LIM-T2
consecutive_failures = 5        # LIM-T6
identical_decisions = 3         # LIM-T4
executions_per_action = 2       # LIM-T3
approval_tools = []             # tools that always need approval in this profile; `run_host_tool` covers every host tool
on_reject = "continue"          # continue | halt; what the approval card's [r]eject does (the card says which); [h]alt always halts
on_cancel = "rollback"          # rollback | keep (M3)
promote = false                 # the `project` profile sets true (M3)
external = false                # may the task communicate outside the host (a remote backend); false in every shipped profile
# effort_max = "standard"       # the highest effort level this profile allows, at most the ceiling's

[policy.exclusions]
materialize = [".git/", ".hg/", ".svn/", "target/", "node_modules/"]            # LIM-W4
secrets = [".env", ".env.*", "*.pem", "*.key", "id_*", ".ssh/", ".aws/", ".gnupg/"]  # LIM-W5

[policy.recovery]
auto_resume = false             # return a cleanly recovered task to running (honoured at a daemon's start only: a command that runs by itself halts it `recovered`)

[host_tools.cargo_test]         # a declared host tool; see Host tools
command = "~/.cargo/bin/cargo"  # absolute, or a name resolved in the read paths that are a bin directory or hold one, never the inherited PATH
args = ["test", "--offline"]    # fixed; host tools run offline
allowed_args = ["--lib"]        # literals the model may add
arg_pattern = "[A-Za-z0-9_:]+"  # what any other added argument must match (a test name)
max_args = 2
effect = "workspace_write"      # the tool writes only inside the workspace (reversible); `external_read` exactly when network = true; host writes are a later release
timeout_ms = 600000             # LIM-H1, 10000–3600000
read_paths = ["~/.cargo/bin", "~/.rustup"]   # the toolchain; the only paths outside the system's the tool can read; a directory holding credentials (`~/.cargo` holds `credentials.toml`), and the data directory or a path that covers it, is refused
env = { RUSTUP_HOME = "~/.rustup", RUSTUP_TOOLCHAIN = "stable" }
# env_allow = ["RUSTFLAGS"]     copied from mimlys's environment
# allow_paths = true            admit arguments that name paths outside the workspace (a `..` component, or a start with `/`, `\`, `~` or a drive such as `C:`); no argument may otherwise, whatever arg_pattern admits; `check` and `status` show it
# network = true                the dependency step: the effect must then be `external_read` (and only then); approval where the profile asks; destinations unbounded

[servers.rypsok]                # an MCP server as a child process; see External tools
command = "rypsok"
args = ["serve", "--config", "/home/you/.config/mimlys/rypsok.toml"]   # a file you own; see External tools
env_allow = ["PATH"]            # copied from mimlys's environment; nothing else is inherited
env_secrets = { BRAVE_API_KEY = "env:BRAVE_API_KEY" }   # by reference, at least 8 characters, redacted everywhere
startup_ms = 15000              # LIM-O6, 1000–120000: the server's start and, since 0.10, a whole listing of its tools
shutdown_ms = 5000              # LIM-O16, 500–30000: the time to end by itself after its input closes, before it is killed with its group; `check` warns below 1000
# max_call_ms = 11000           # the server's declared maximum call time; no tool deadline falls below it
[servers.rypsok.tools.web_search]   # a declaration admits the tool to the ceiling
effect = "external_read"        # external_read | external_write; an undeclared tool is external_write
idempotent = true
timeout_ms = 10000              # LIM-O5, 1000–600000
[servers.rypsok.tools.web_fetch]
effect = "external_read"
idempotent = true
destination_arguments = ["url"] # checked against the task's network grants before every call
timeout_ms = 15000

[interpreters.javascript]       # optional: the shipped build applies without this section
module = "/path/to/qjs-wasi.wasm"   # default: <data_dir>/interpreters/<sha256>.wasm
sha256 = "42a732a6…"            # must match the file; a mismatch is never loaded

[sandbox]                       # the guards of run_script and run_wasm
fuel = 10000000000              # LIM-S1
deadline_ms = 30000             # LIM-S2
memory_mib = 256                # LIM-S3
output_bytes = 1048576          # LIM-S4, 64 KiB – 16 MiB

[workspace]
max_bytes = 1073741824          # LIM-W1, 64 MiB – 64 GiB
max_files = 200000              # LIM-W2
# retention_days does not exist: nothing expires; `mimlys task delete` removes a task

[logging]
level = "info"                  # error | warn | info | debug | trace
debug_prompts = false           # true logs requests and replies (redacted) at any level, and warns at start
```

The log is one JSON object per line on standard error. A line written while a
task's step runs carries that step's ids in `span`: `task_id`, `step_id` and,
once the step has an action, `action_id`; a line written outside a step (at
start, say) has no `span`. With `debug_prompts = true`, each model request's
messages and each model reply are written as lines of their own ("model
request message" and "model reply"), whatever `level` is: the switch is the
request. They pass the same redaction as every line: the backend key and every
`env:` secret never appear. With the option off, nothing of a prompt, a file or
a reply is written, at any level. The option warns at start because the goal,
file content and the model's output are then in the log.

## Several backends

`[backends.<name>]` is a table: one section for each model you may want to
run, with the keys shown above. A name is lowercase letters, digits, `_` and
`-`, at most 32 characters, starting with a letter or a digit (`default`,
`small`, `qwen-7b`).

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

- **A task runs on the backend named `default`.** Nothing chooses another for
  you, and nothing falls back to one: in a file without a `default`, `check`
  and `status` work and say that there is none, and every command that creates a
  task or runs a step stops with that line, which lists the backends that are
  configured. That is every command that can lead to a step: `run`, `task new`,
  `task resume`, `approve`, `reject`, `answer`, and `grant` and `revoke` too (a grant
  or a revocation can set a task running again), each refused before anything is
  created, granted, revoked or run. The one exception is a task at an [effort
  level](#effort-levels) whose `[effort.<level>]` names another backend: it runs on that
  one, and on no other.
- **Two entries on one URL must agree on `max_in_flight`.** The limit is counted
  for the URL (one gate for all your runtimes), so two limits for one count cannot
  both hold; `check` refuses the file and names both entries. Two URLs are
  one when they have the same scheme, host and port: the path, the case of the
  host and a user name do not make another. `localhost` and `127.0.0.1` are two
  URLs to mimlys, which does not resolve names.
- **`status` shows each of them**: whether it answers, whether its model is listed and in memory, the transport in force, the engine's context against what a request needs, and the last fitness probe with its date. The backends are probed at once, so `status` takes no longer with three than with one (the limit is five seconds for all of them). One that cannot be used as configured (`structured_output = "schema"` against a server that refuses a schema, a `fake` script that cannot be read) is said on its own line, `cannot be used: <the reason>`, and the others are shown all the same; `status` still ends with exit code 0. See [`status`](./cli.md).
- **Version 1.** A file with `config_version = 1` (one `[backend]`) was read through 0.15, as
  `[backends.default]`. From 0.16 it is refused, whatever else it holds, with one message
  (`invalid_request`, exit code 1; `status` says `configuration_invalid` with the same error):
  `config_version = 1 is no longer read: set config_version = 2 and rename [backend] to
  [backends.default]`. To move a file, make those two edits. `[backend]` under
  `config_version = 2` is refused too, naming the form it needs. Messages name keys in the
  version-2 form (`backends.default.timeout_ms`).

## Effort levels

A task is created at one of three levels, `quick`, `standard` or `deep`. A level is **a budget,
never a permission**: it sets how many steps a task may take, how long it may run, how much of
the history it sends, and which backend (which model) it runs on. It grants no tool, no path, no
destination and no effect, and the approvals, the confinement and the checks are the same at every
level. You choose it when you create the task, and it never changes during the task.

```toml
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

`model` is the name the engine lists for the model; `mimlys init` fills it in from that list. For `llama-server` it is the file's name: the first part of a model in parts. Qwen's [listing of the 14B build](https://huggingface.co/Qwen/Qwen2.5-14B-Instruct-GGUF) has three parts, `qwen2.5-14b-instruct-q4_k_m-00001-of-00003.gguf` to `-00003-of-00003.gguf`; they go side by side, and `llama-server -m` names the first.

- **`quick` stops a task that wanders sooner.** It ships two keys: `steps = 22` and `deadline =
  "10m"` (measured: [the M8 report](../maintainers/m8-report.md)). It does **not** make a task that
  completes any faster: the same task takes the same requests at `quick` as at `standard`. To make
  `quick` faster, name a smaller model's backend in `[effort.quick]`.
- **`standard` is today's behaviour exactly.** It ships no key, so a task at `standard` runs on
  `default` with the budgets of its profile, as it did before levels existed. A configuration of
  0.12 loads unchanged and runs at `standard`.
- **`deep` is the larger model you name.** It ships no key, because only you can name your
  larger model, and `--effort deep` is **refused until `[effort.deep]` is configured**, saying what to set
  and creating nothing. Budgets alone would cost more and finish nothing more: the M4 task never needed
  more than 11 steps. A level other than `standard` that has no key is refused in the same way.
  - **A level is as good as its backend, and a backend is an engine and a model.** The same 14B file
    completed the M4 task on Ollama (5 of 5) and not on a CPU `llama-server` (0 of 5), and the
    fitness probe said `acts` for both. The probe tells whether a model acts, never whether it
    finishes a task, and the engine matters as much as the model ([Is this model
    appropriate?](#is-this-model-appropriate-mimlys-model-probe)).
  - **On one consumer GPU** a level on another model pays one swap, 2.4 to 5.8 s, at the task's
    first request; two `llama-server` processes pay none.

**The keys.** Each level is an overlay of five keys; a key a level leaves out is the profile's (and,
for the backend and the context budget, `default`'s). The order is: **a flag** (`--steps`,
`--deadline`) wins over the level, the level over the profile, the profile over the register's
default, and the ceiling bounds all of them. The guard counters (consecutive rejections, failures,
identical decisions, executions per action) are the profile's alone. A key in your file replaces the
one a level ships with, key by key.

| Key | Meaning | Range |
|---|---|---|
| `backend` | a name from `[backends]` | configured; a level that names none runs on `default` |
| `steps` | the step budget | 1–1000, at most `[policy.ceiling] max_steps` |
| `deadline` | the time budget, written as `--deadline` is (`30s`, `15m`, `2h`, `1d`) | 1 minute – 24 hours |
| `context_chars` | the characters sent to the model at each step; leave it out and the task's budget is its backend's, as it is at each step | 4000 – 1 000 000, at most the backend's own |
| `recent_steps` | the latest steps sent whole when the context is over its budget | 1–50 (6 when no level sets it) |

**Choosing.** `--effort <level>` on `run` and `task new`; a name that is not one of the three is a
usage error (exit code 2). Without it a task is at `standard`, or at the lower level `effort_max`
allows. A fork takes its source's level unless you give `--effort`, with its keys read from your
file now. The first line of `run` and `task new` says the level, who chose it, and what the task runs
with.

**`effort_max`**, in `[policy.ceiling]` and in each `[policy.profiles.<name>]`, is the highest level
that profile allows (absent means `deep`); a profile's is at most the ceiling's. `--effort` above it
is refused naming what sets it, and a task created without the flag gets `standard`, or the bound
when that is lower.

**What `check` refuses**, each case naming the level, the key and the bound: a level name other than
the three; a backend that is not configured; a `context_chars` above its backend's; a `steps` above the
ceiling's `max_steps`; a `deadline` or `recent_steps` outside its range; and levels that do not all
run on local backends, or all on one remote endpoint (a level never changes where a task's data goes,
and effort is a budget, never a permission); an `effort_max` that is not a level, or a profile's above
the ceiling's.

**What a task records.** `task.created` and the task record carry the level, who chose it
(`user`, `default` or `fork`) and the envelope, every key resolved: what the task runs with, not what the
file said. The one exception is `context_chars`, recorded only when the level sets it: otherwise the
task's budget is its backend's `context_chars` **as it is at each step**, so that lowering it for an
engine whose window is too small (the remedy `status` gives) reaches a task that overflowed too, and a
level's own value is bounded by the backend's as it is then. `task show` says which it is, the level's
or the backend's, with the value. A later change of `[effort.*]` applies to new tasks only; `resume --extend-steps` and
`--extend-deadline` extend a task as they always did, and `task show` shows both the envelope and the
extension. The backend is found by its **name** at every start, so a restart finds it again; if its
name is no longer in your file, the start is refused naming the backend and the ones that are
configured, the task stays as it was, and nothing moves it to another backend (a task found `running`
when its backend is gone is halted `backend_unavailable`, its `halt_detail` `backend_not_configured`
naming the backend and the configured ones, with nothing sent; and so is one whose backend is
configured but cannot be made, a key by reference that the environment does not hold for example, its
`halt_detail` `backend_unusable` with the reason. Either halt prints both ways on: fix the
configuration and `resume`, or fork the task onto another level with
`task new <goal> --from-task <task> --effort <level>`). **A task is not created when its backend does not answer**: `run`, and `task new`
without `--hold`, at every level and with or without `--effort`, say the backend's name and the reason
and create nothing, and tell you to fix `[backends.<name>]` (and `[effort.<level>]` only when that level's
`backend` key chose the backend); `task new --hold` starts nothing and contacts no backend. If the backend serves
another model under the same name, the task goes on, and the start says both models, in a line that begins `notice: backend` and
names the backend, the model it serves now and the model the task last ran with. A command that follows the
task says it too, once, when the first step of the new model is recorded (the event `task.model_changed`: the
backend, the model before and the model now), and each step records the model it was decided with.

`mimlys status` lists the three levels with their backends and keys, and says `not configured` for a
level that would be refused. `mimlys task show` says what a task cost: see [`task
show`](./cli.md).

### Where a backend is: `locality`

`locality` says whether the model runs on this machine (`local`, the default) or
elsewhere (`remote`). Since 0.13 mimlys **checks the declaration against the URL**,
and refuses a configuration that says `local` for a server that is not on this
machine:

- `local` is allowed only for a loopback host: `localhost`, an address of
  `127.0.0.0/8` (`127.0.0.1`, `127.1.2.3`), or `::1`. The host is read as it is
  written in the URL, after the parse the HTTP client itself makes, and **never
  resolved**: a name that resolves to a loopback address is not loopback.
- Anything else must be `remote`, or the file does not load: the error names the
  backend and the host (`192.168.1.20`, `api.example.org`). That includes a
  server in your own network, `0.0.0.0` (the address a server listens on, not one
  to send to), `localhost.` with a dot at its end and `box.localhost` (other
  names, which a resolver decides), and `::ffff:127.0.0.1` (an IPv4 address in an
  IPv6 form: write `127.0.0.1`). A user name in the URL is not the host:
  `http://127.0.0.1@example.org/` is `example.org`. A URL that has no host, is not
  `http` or `https`, or has an IPv6 zone (`[fe80::1%eth0]`) is refused whatever is
  declared.
- `remote` is allowed for any host, a loopback one too: a tunnel to a machine
  elsewhere (`ssh -L 8080:gpu-box:8080`) looks loopback and is not, so you say
  `remote` for it. `remote` needs `policy.remote_backend_allowed = true`, and a
  task whose profile has `external = false` (every shipped profile) is refused
  a remote backend when it is created.
- A 0.12 file that declared a LAN address `local` stops loading and says so. The
  fix is `locality = "remote"` (with the permission and a profile that has
  `external = true`), or a loopback URL.

The `fake` backend has no URL and sends nothing anywhere: there is nothing to
compare its declaration with.

**At every start, not only at the creation.** The rule about a remote backend and a
profile with `external = false` is checked again at every start of a task: `task
resume`, an approval, a rejection or an answer that sets it running again, and a
task a daemon's start recovered under `recovery.auto_resume` (**the option is honoured at a
daemon's start only:** a daemon drives the task it set running, and a command that runs by itself
has nothing to drive it, so its recovery halts the task `recovered`, as with
`auto_resume = false`, whatever the file says; you resume it as any recovered task). The file is read when mimlys
starts, so a task made while the backend was local can meet it declared `remote` at
its next start; it then halts with the reason `policy`, with a line that names the
backend and the profile, and nothing is sent to the backend, not even the probe. To
go on, make the backend local again, or set `external = true` in the profile (with
`policy.remote_backend_allowed = true`) and resume. The halt says which rule stopped
the task, for a script as for a person: `task show --json` has `halt_detail` beside
`halt_reason` (`{"rule": "remote_backend_forbidden", "backend": "default", "profile":
"workspace"}`), and so does the halt's `task.state_changed` event. A halt `policy` has two
other causes: a completion check that the policy did not allow to run, whose `rule` is
`completion_check_refused`, and a task found `running` whose profile is not in the file (see
below), whose `rule` is `profile_not_in_policy` and which names the profile
(`{"rule": "profile_not_in_policy", "profile": "scribe"}`). A halt for any other reason has no `halt_detail`, and neither has a
task recorded before 0.13.

**A task keeps the profile it was made under.** If you
take that profile out of the file, a task that waits at its card or for its answer keeps waiting,
and `task show` still shows the card, with `[r]eject` and nothing of what it does. Every decision
that would set the task running is refused before anything is recorded, `invalid_request` with
`profile <name> is not in the policy`: `approve` (of an action and of a plan), `answer`, `reject`
(including `--halt`) and `task resume`. The task stays as it was; put the profile back and the
same command goes through. A task that is running anyway under a profile that is gone (a `revoke`
that rejected its pending action, or a task a daemon's start recovered under `recovery.auto_resume` after
you edited the file) is halted `policy` at its next step, with a line that names the profile, and
nothing is sent. `resume` it once the profile is back.

**A redirect is never followed.** A backend that answers a request with a redirect (`301`,
`302`, `303`, `307` or `308`) is treated as a backend that did not answer: mimlys does not go to
the address it names, so a `local` engine cannot pass a task's content, or your key, to another
host. The request fails like an unreachable backend, **naming the host the redirect points to**
(never the whole address, which can carry a password), is retried as for any failed request, and
then the task halts `backend_unavailable`; `status` shows the backend `unreachable`, with the
host on its line. If your `url` is an address that redirects (a proxy, a load balancer, a URL
that moved), write the address it leads to.

## A local model

`kind = "openai_compatible"` talks to any server with the chat-completions
API. Two that run on your own machine.

**What was measured to work.** Under 0.8's decision format no local model
measured completed a task (the [M4 report](../maintainers/m4-report.md), §6).
0.9 asks for decisions through the engine's native function calling (the
decision transport, below), and with it Qwen2.5-7B-Instruct (Q4_K_M) repaired
the M4 task in 9 of 10 runs: 4 of 5 on llama.cpp and 5 of 5 on Ollama, the run
that did not finish ending in a question to the user. That is one model, one
task and ten runs on one machine; a model that does not return structured
calls does not act. The example below shows how a model is configured; it does
not promise that your model drives a task.

```sh,untested=install,both-shells
# llama.cpp: a context of 16 384 tokens, the chat template with tools
llama-server -m qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf --port 8080 -c 16384 --jinja
# Ollama: the same files, with the context set in a Modelfile (see below)
ollama serve
ollama create qwen2.5-7b-instruct-16k -f Modelfile
```

```toml
config_version = 2

[backends.default]
kind = "openai_compatible"
url = "http://127.0.0.1:8080/v1"      # Ollama: http://127.0.0.1:11434/v1
model = "qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf"   # Ollama: qwen2.5-7b-instruct-16k
```

Before a task runs, and for `mimlys status`, mimlys probes the server
within five seconds: whether it answers, whether the model is listed (a name
without a tag also matches Ollama's `<name>:latest`; a name with a tag matches
only exactly), and
how decisions are asked for (the decision transport, below), and, for the
envelope transport, which structured-output mode it accepts.
`structured_output = "auto"` tries the decision schema, then plain JSON mode,
then nothing, and `status` shows the result; `run` says so once when it
ended at plain text. In every mode the runtime parses the model's text
strictly: a mode changes how often the model succeeds, never what the runtime
accepts. `schema` on a server that refuses it is a startup error naming the
fix. A probe that times out while the engine loads its model says
`timeout (the model may still be loading)`; the transport is then settled by
the first request of the task, which has the whole request deadline.

### The decision transport

`decision_transport` says how the model's decision reaches the runtime.

- `tool_calls` asks for it through the engine's native function calling: every
  granted tool is offered as a function (its name with `.` written `__`, so
  `server.tool` is `server__tool`; its parameters a JSON schema generated from the
  tool's definition), beside four more: `plan`, `ask_user`, `complete` and
  `give_up`. The reply must carry exactly one structured call naming one of the
  functions, with one JSON object as its arguments. Anything else (no call, two,
  an unknown name, arguments that are not one JSON object) is `malformed`, like a
  reply that is not one JSON object in the other transport, and the
  runtime changes nothing to make it pass: **a call written into the reply's
  text is never read**, and text written beside a structured call is not read or
  kept (`decision.received` records only its length, `text_chars`). The call
  then passes the same twelve validation stages as any decision.
- `envelope` asks for the decision as one JSON object written as text, as 0.8
  did; `structured_output` applies to it only.
- `auto` (the default) sends one request with one function when it probes: if
  the engine accepts `tools`, the transport is `tool_calls`; if it refuses them
  (for example llama.cpp started without `--jinja` answers HTTP 500 `tools param
  requires --jinja flag`) it is `envelope`, and `status` shows the engine's
  reason beside it. `status` always
  shows the transport in force, and whether the engine accepts
  `parallel_tool_calls: false`, which mimlys sends where it does.
  `tool_calls` configured on an engine that refuses `tools` is not
  replaced by the envelope: the task halts `backend_unavailable` and `run` and
  `status` give the engine's reason.

In the `tool_calls` transport an MCP tool can be left out of the functions
because its name cannot be one: written with `.` as `__` (`server.tool` is
`server__tool`) it is longer than 64 characters, or it equals another tool's.
`status` lists it in its server's `unavailable` with the reason
(`function_name_invalid`, `function_name_collision`), and the model is told once
that the tool is unavailable; the remedy is a shorter server or tool name.

Whether a model returns structured calls depends on the model, not on the
engine. In the spike that measured this (S2, three models on llama.cpp and
Ollama, Q4_K_M): Qwen2.5-7B-Instruct returned structured calls in 378 of 378 replies;
Qwen2.5-Coder-7B and Qwen2.5-Coder-14B in none of 391, writing the call into the text
instead. With `tool_calls`, such a model does not work, and mimlys does not
read the text to make it; with `envelope`, the models measured under 0.8 did not
complete a task either (the M4 report, §6). Other models are not measured.

**Proxies.** `mimlys interpreters install` honours the system's proxy variables (`HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`, `NO_PROXY`), since the artifact comes from the internet. Requests to the model backend never go through a proxy: the engine is on this machine.

**Ollama and the context length.** Ollama's OpenAI-compatible endpoint cannot
set the context length, and the model runs with 4096 tokens unless its own
settings say otherwise; a request of a task, with its `tools`, is larger. Set
`num_ctx` where Ollama reads it, in the Modelfile (the spike used 16384), and
create the model from it:

```text
FROM ./qwen2.5-7b-instruct-q4_k_m-*.gguf
PARAMETER num_ctx 16384
```

The `*` matches both parts of the model (`-00001-of-00002.gguf` and `-00002-of-00002.gguf`, from [Qwen's listing](https://huggingface.co/Qwen/Qwen2.5-7B-Instruct-GGUF)), which stand side by side in the Modelfile's folder; Ollama's own page on importing a model says to name the parts of a split model this way. Naming the first part alone does not work: `ollama create` stops with `invalid split GGUF: … has 1 shards, expected 2`. The project ran `ollama create` (Ollama 0.40.22) with this Modelfile on the two parts of the 7B build, and it made the model, with `num_ctx 16384` and the tools capability; the 14B build, in three parts, was not run with it.

```sh,untested=install,both-shells
ollama create qwen2.5-7b-instruct-16k -f Modelfile
```

This is what run B measured: the GGUF files with their own chat template. `FROM qwen2.5:7b-instruct` (the Ollama library's tag) gives the same weights with Ollama's template, which was not measured, and the spike saw a template change what a model returns.

llama.cpp takes the context length when it starts (`-c 16384`) and needs its chat
template with tools, which current builds enable by default (`--jinja`). With
`--parallel N` the `-c` is shared among the N slots: `-c 8192 --parallel 2` gives
4096 per request, so a context of 16384 per request is `-c 32768 --parallel 2`, or
`-c 16384 --parallel 1`.

**What `status` and `run` say about the context.** Inside the same probe and its bound
(5 000 ms), mimlys reads the engine's context length where the engine states it:

- llama.cpp: `GET /props`, the per-slot `n_ctx` (what one request gets) and `total_slots`.
- Ollama: `GET /api/ps`, the `context_length` of the configured model when it is loaded (the
  value in force); else `POST /api/show`, the `num_ctx` of the model's parameters; else it is
  unknown. Ollama chooses its default context when it loads the model, from the memory of the
  machine (4096 on a 16 GB GPU, more on a larger one), and `/api/show` does not report it (its
  `model_info` holds the model's trained maximum, which is not the context in force), so a
  default is never assumed.

It compares the length with what a request can need: `context_chars` at the lowest
characters per token measured for the decision transport in force (3.35 for `tool_calls`,
4.32 for `envelope`; the M4 report, sections 6 and 7), plus `max_tokens`. With the defaults
that is about 13 649 tokens in `tool_calls` and 11 504 in `envelope`. `status` shows
`context: <n> tokens per request (needs about <m>)`; where nothing is reported,
`context: unknown (needs about <m>)`, and for an Ollama that has not yet loaded the model
`context: unknown (Ollama sets it when it loads the model; needs about <m>)`. When the length
is below the need, one `warning:` line says what to set: `PARAMETER num_ctx` in the Modelfile
for Ollama; `-c` for llama-server (with more than one slot, the whole `-c`, or
`--parallel 1`). `run` and the other commands that start a task print the same line once, on
standard error, after the probe; and when the probe could not read an Ollama's context, they
read `/api/ps` once more after the first reply from the model, when it is loaded, and warn
then. It is a warning only: the task goes on, and a request that does not fit makes the engine
truncate it or fail.

One request is sent per step, with the whole context (`context_chars`
characters at most; `mimlys metrics` reports characters per prompt token so
you can set it from the model's window), the completion bound and the
deadline. A transport failure or a server error is retried with the
identical request, then the task halts `backend_unavailable`; resume it
when the server is back. The first four segments of the context are
byte-identical from step to step, so an engine with a prompt cache reuses
them; `metrics` shows the measured prefix ratio and the cached tokens the
server reports.

A backend on another machine is `locality = "remote"`: it needs
`policy.remote_backend_allowed = true` and a profile with `external = true`,
and `status`, the task's versions and the `runtime.started` event all say
so. The key is a reference, never a value; its resolved value is redacted
from observations and logs.

### Is this model appropriate? `mimlys model probe`

A model that answers is not the same as a model that acts. Some models never
return the structured call the runtime reads, and a task with one of them plans
for as long as its budget lasts. `status`
tells you whether the engine answers and accepts tools; **`mimlys model probe`
tells you whether the model acts**, on this machine, under the transport in
force, before you wait on a task to find out.

The examples here use the scripted model, so that they run anywhere: the script makes the edit the
probe asks for, so each backend is found to act. With a model of your own, the same commands
measure it. Make a script, and a configuration of its own with two backends that read it and keep
its data in the folder:

On Linux and macOS:

```sh,tested
mkdir -p mimlys-tryout
cat > mimlys-tryout/script.json <<'EOF'
[
  {"decision": "act", "tool": "replace_in_file", "arguments": {"path": "probe.txt", "find": "red", "replace": "blue"}},
  {"decision": "complete", "summary": "done"}
]
EOF
cat > mimlys-tryout/try.toml <<EOF
config_version = 2

[runtime]
data_dir = "$PWD/mimlys-tryout/data"

[backends.default]
kind = "fake"
script = "$PWD/mimlys-tryout/script.json"

[backends.small]
kind = "fake"
script = "$PWD/mimlys-tryout/script.json"
EOF
config=mimlys-tryout/try.toml
```

On Windows:

```powershell,tested
New-Item -ItemType Directory -Force mimlys-tryout | Out-Null
@'
[
  {"decision": "act", "tool": "replace_in_file", "arguments": {"path": "probe.txt", "find": "red", "replace": "blue"}},
  {"decision": "complete", "summary": "done"}
]
'@ | Set-Content -Encoding ascii mimlys-tryout\script.json
@"
config_version = 2

[runtime]
data_dir = '$PWD\mimlys-tryout\data'

[backends.default]
kind = "fake"
script = '$PWD\mimlys-tryout\script.json'

[backends.small]
kind = "fake"
script = '$PWD\mimlys-tryout\script.json'
"@ | Set-Content -Encoding ascii mimlys-tryout\try.toml
$config = 'mimlys-tryout\try.toml'
```

```sh,tested,both-shells
mimlys --config "$config" model probe                    # every local backend, one after the other
mimlys --config "$config" status                         # shows the last result of each, with its date
```

```sh,tested,both-shells
mimlys --config "$config" model probe small              # one backend, by the name in [backends.<name>]
```

The probe runs one small task against the real model, in a scope that mimlys
makes for it under the data directory (`tmp/probe-<id>/`) with one file of one
line, `color: red`. The goal is fixed: *Change the word red to blue in the file
probe.txt.* The model has three built-in tools, `read_file`, `write_file` and
`replace_in_file`, and nothing else: no promotion, no host tool, no server, no
network, and nothing of your projects or your tasks. It may take at most 8 steps
and 120 seconds (limits LIM-E2 and LIM-E3, measured in the
[M8 report](../maintainers/m8-report.md)). When it ends, **mimlys reads the file itself**: the model's word that
it is done is never the answer.

| Class | What it says |
|---|---|
| `acts` | The model made the edit and said it was done, and the file was found as asked. |
| `incomplete` | It proposed an action, but did not get there. The detail says how it ended (below). |
| `plans_only` | It never proposed an action: it planned, asked or gave up first, or said it was done without doing anything. The detail says how it ended (below). |
| `no_structured_call` | Every reply was malformed. The model does not return the structured call the runtime reads; try the other `decision_transport`, or another model. |

**What counts as proposing an action** is the model's decision, not whether the call
worked: a call to a tool that mimlys refuses (a value of the wrong type, a tool that
does not exist, a path outside the workspace) is still an action proposed, and a
model whose every call to `write_file` is invalid is `incomplete`, not `plans_only`:
it acts, badly, which is not what `plans_only` says. A reply that does not parse as
a decision at all is not known to be a call.

`incomplete` and `plans_only` both say how the probe ended, in the **detail**:

| Detail | How it ended |
|---|---|
| `not_finished` | It did not finish within the steps and the time, or the guards of the task (too many rejected decisions in a row, the same decision again and again) stopped it. |
| `not_verified` | It said it was done, and the file was not as asked. |
| `asked_user` | It asked you a question, and nobody answers in a probe. |
| `gave_up` | It gave up. |

**An engine that cannot be reached is said and not recorded.** When no reply comes
from the backend, the command says `unreachable`, exits 1, and writes nothing: the
last measurement of that backend stays, because it says what the *model* does, and
whether the engine answers is what `status` shows live. (`--json` lists it under
`not_measured`, with `"class": "unreachable"`.) A record that an earlier build of
0.13 wrote with `unreachable` in it is shown by `status` as a result of a class this
release does not know, with its date, and is replaced by the next probe of the backend.

With each recorded class the probe records the steps it took, the model's time per step,
the transport, the model's name and the date, in `probe-results.json` in the data
directory, one entry per backend (the latest). `status` shows it as *measured on
this machine on* the day, and says so when the result was measured with another
model than the backend names now. The probe's task, its workspace and its scope
are deleted when it ends, whatever the class; it writes no event into the history
of your tasks, and it never touches your projects. A probe that a crash cut short
is removed by the next command that writes.

- **Without a name** every local backend is probed, `default` first, and the
  remote ones are left out: the command says which, and how to probe one.
- **A remote backend** is probed only when you name it (and
  `policy.remote_backend_allowed` is set). The command first says that it sends one
  fixed mini-task, the file of one line and the goal above, **and nothing of
  yours**. The probe's profile then says `external = true` for that one task; every
  other profile is unchanged.
- **It writes**, so it does not run beside another runtime of this data
  directory: while another process holds the store it is refused, with that
  process's id and the time it began (as is every command that writes). Its requests take the engine's gate like a
  task's (`max_in_flight`), and Ctrl-C ends the wait for it, or the request in
  flight, within five seconds; the probe's task and scope are deleted, no class is
  recorded, and one line says so.
- A result is a measurement of one model on one machine on one day. It is not a
  guarantee: a model that `acts` on this task may still fail yours. **The probe
  tells whether a model acts, never whether it finishes a task**, and the engine
  matters as much as the model: in the [M8 report](../maintainers/m8-report.md)
  one 14B file `acts` on Ollama and on a CPU `llama-server`, yet it finished the
  M4 task on Ollama only. Before you rely on a backend for long tasks, try it on
  one of yours.

## Host tools

Every `[host_tools.<name>]` section declares a program the model may run
through `run_host_tool`, under the confinement of this machine and never
otherwise; the [Host tools](./host-tools.md) chapter walks through
`cargo test`. The declaration is what admits the name to the ceiling. One
grant does the rest: a task with a `host_tool:<name>` grant sees
`run_host_tool` for that tool (`--grant host_tool:cargo_test`, or
`host_tools = ["cargo_test"]` in a profile for every task created under
it). `run_host_tool` is never written in `tools`; `approval_tools` may name
it to ask you before any host tool runs. A host tool writes only inside the
workspace in this release. `mimlys status` shows the tier and every clause
with the primitive that holds it; `mimlys toolchain list` shows the read set
the worker runs under.

`[policy.ceiling] cpu_share` is the share of the machine's cores a host tool's
tree may take, as a whole percent from 1 to 100 (the default, 50, is half the
cores; a tree always has at least one core). A value outside the range is
refused at load, with the key and the range. It is the CPU part of clause C
and never changes the tier; what it does on each system, and what to do where
the system cannot enforce it, is in [Host tools](./host-tools.md#the-cpu-share).

## External tools

Every `[servers.<name>]` section is an MCP server mimlys starts as a child
process when a task first needs it. Its tools appear as `<name>.<tool>`;
the [External tools](./external-tools.md) chapter walks through rypsok.
Declaring a tool under `[servers.<name>.tools.<tool>]` is what admits it to
the ceiling: a profile may then list it, or a task may be granted it.
`mimlys check` prints every admitted external tool with the declaration
that admits it, and warns about a tool named in `policy.ceiling.tools`
without a declaration, because such a tool runs as `external_write`, not
idempotent, with approval required.

## Profiles

The three shipped profiles are `read_only` (the three reading tools),
`workspace` (the eight built-in tools) and `project` (the same, with
promotion); none of them permits external communication (`external =
false`) and none grants a host tool. A profile section with the name of a
shipped profile changes only the keys it names. A new profile must list its
`tools`; every tool and every `approval_tools` entry must be in
`policy.ceiling.tools` (`run_host_tool` in `approval_tools` is the one
exception), and every `host_tools` entry must be a declared host tool.

Grants of the kinds `host_read` and `host_write` are reserved: no tool reads
or writes a host path through them yet, so `mimlys grant` refuses them and
the ceiling roots are refused when non-empty, each with the reason. They
return when a tool carries that effect.

## Interpreters

`run_script` runs a language only when an interpreter module for it is
configured and installed. mimlys ships one pinned build per language it
knows (`javascript`: QuickJS-NG v0.17.0 as a wasip1 module); `mimlys
interpreters install <language>` downloads it, verifies the SHA-256 the
binary carries and stores it under `<data_dir>/interpreters/`. One download
is given two minutes; a transient failure (no connection, a timeout, HTTP 429
or 5xx) is retried three times, after 1, 2 and 4 seconds, with one `info` line
each; any other answer (a 404, say) is not retried. When the download still
fails, the error is `unavailable` (`component: "download"`), it names the URL,
the last status and the remedy: obtain the artifact another way and run
`mimlys interpreters install <language> --from FILE`, which verifies the same
hash. A section
`[interpreters.<language>]` overrides the path or the hash; a language mimlys
does not ship needs both `module` and `sha256` (and `script_name` for the
file the source is written to under `/tmp`). The worker refuses a module
whose hash is not the configured one, and `status` says so. A module is
admitted to the confinement as **the file it is** (RFC 017), never as the
folder that holds it: a module kept in `~/Downloads` does not make
`~/Downloads` readable to the worker or to a host tool. The same holds for the
worker binary, so a host tool installed beside mimlys declares its directory
in its own `read_paths` (see [host tools](./host-tools.md)).

## Logs

Logs are JSON lines on standard error with timestamp, level and event.
Prompt content, file content and secrets never appear at `info`.
