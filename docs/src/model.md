# Your model

A task needs a model that mimlys can ask for each decision. The model runs in an
engine on your machine, and mimlys talks to the engine over the
OpenAI-compatible chat-completions API. This page says which engines work,
what was measured and what CI runs, how to give an engine the context a task
needs, how the model's decision reaches mimlys, and how `mimlys model probe`
tells you whether your model acts.

The keys of a backend are in [Configuration](./reference/configuration.md#several-backends).
[Getting started](./getting-started.md) walks through the first model, step by step.

## What was measured

**Engines.** `llama-server` (llama.cpp), Ollama, or any other server with the
chat-completions API (`mimlys init --engine other`). mimlys never downloads a model.

**The model measured on whole tasks.** Qwen2.5-7B-Instruct (Q4_K_M) repaired
the measured task in 9 of 10 runs: 4 of 5 on llama.cpp and 5 of 5 on Ollama.
The run that did not finish ended in a question to you. The task is a
JavaScript module with an off-by-one and a test that fails until it is
fixed. That is one model, one task and ten runs on one
machine: a result to repeat on your own, not a promise that your model drives a
task. The report is [section 7 of the report on context sizes and the
backend](./maintainers/m4-report.md#7-run-b-2026-11-10-the-repair-through-native-tool-calls).
The commands in this book name this model's files.

**What decides it.** Three models were tried on both engines, three runs a cell.
Asked for the decision as native function calls, Qwen2.5-7B-Instruct returned
structured calls in 378 of 378 replies. Qwen2.5-Coder-7B and Qwen2.5-Coder-14B
returned none in 391: they wrote the call into the text, which mimlys never
reads. Asked for the decision as text (the `envelope` transport, below), no
model of the three acted in 102 runs
([the same report, section 6](./maintainers/m4-report.md#6-run-b-first-attempts-2026-11-07-and-2026-11-08-no-repair)).
A model that does not return structured calls does not act. Other models are not measured.

**What CI runs.** Every change is tested with a small model, Qwen3-4B-Instruct-2507
at Q6_K (3.3 GB, Apache-2.0), on Linux, macOS and Windows: the first hour of
[Getting started](./getting-started.md) runs against it, and a whole task runs on
each of the two engines. It is the smallest of the models tried that finished
the task on every platform and both engines
([how it was chosen](./maintainers/m4-report.md#8-the-small-model-on-ci-2026-12-20-which-model-the-model-job-runs)).

## A local model

Two engines that run on your own machine, started with the model's files and the
context a task needs (see [The context an engine needs](#the-context-an-engine-needs)):

```sh,untested=model,both-shells
# llama.cpp: a context of 16 384 tokens, the chat template with tools
llama-server -m qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf --port 8080 -c 16384 --jinja
# Ollama: the same files, with the context set in a Modelfile (see below)
ollama serve
ollama create qwen2.5-7b-instruct-16k -f Modelfile
```

A backend that points at one of them:

```toml
config_version = 2

[backends.default]
kind = "openai_compatible"
url = "http://127.0.0.1:8080/v1"      # Ollama: http://127.0.0.1:11434/v1
model = "qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf"   # Ollama: qwen2.5-7b-instruct-16k
```

`mimlys init` writes this for you and fills `model` in from the engine's list.
For `llama-server` the name is the first file of a model in parts.

Before a task runs, and for `mimlys status`, mimlys probes the engine within five seconds
([LIM-M4](./maintainers/limits-and-defaults.md)). It finds out:

- whether the engine answers;
- whether the model is listed (a name without a tag also matches Ollama's
  `<name>:latest`; a name with a tag matches only exactly);
- how decisions are asked for (see [The decision transport](#the-decision-transport));
- for the `envelope` transport, which structured-output mode the engine accepts.

`structured_output = "auto"` tries the decision schema, then plain JSON mode, then nothing,
and `status` shows the result; `run` says so once when it ended at plain text. In every mode
mimlys parses the model's text strictly: a mode changes how often the model succeeds,
never what mimlys accepts. `schema` on a server that refuses it is a startup error naming
the fix. A probe that times out while the engine loads its model says `timeout (the model
may still be loading)`; the first request of the task, which has the whole request
deadline, settles the transport then.

One request is sent for each step, with the whole context (at most `context_chars`
characters; `mimlys metrics` reports characters per prompt token, so you can set it from
the model's window), the completion bound and the deadline. A transport failure or a server
error is retried with the identical request; then the task halts `backend_unavailable`, and
you resume it when the engine is back. The first four parts of the context are
byte-identical from step to step until a grant changes, so an engine with a prompt cache
reuses them; `metrics` shows the measured prefix ratio and the cached tokens the engine
reports. mimlys never sends a request to a backend through a proxy.

A backend on another machine is `locality = "remote"`: see
[Where a backend is](./reference/configuration.md#where-a-backend-is-locality).

## The context an engine needs

A request of a task, with its tools, is larger than an engine's default context. **The
measured setting is a context of 16 384 tokens,** and the commands in this book use it.
`context_chars` (32 000 characters by default) is about 9 600 tokens at the lowest ratio
measured, and a request adds up to `max_tokens` for the answer: with the defaults an engine
needs about 13 649 tokens ([below](#what-status-and-run-say-about-the-context)), and `status`
warns when the engine reports less.

### Ollama and the Modelfile

Ollama's OpenAI-compatible endpoint cannot set the context length, and the model runs with
4096 tokens unless its own settings say otherwise. Set `num_ctx` where Ollama reads it, in
a Modelfile, and create the model from it:

```text
FROM ./qwen2.5-7b-instruct-q4_k_m-*.gguf
PARAMETER num_ctx 16384
```

The `*` matches both parts of the model (`-00001-of-00002.gguf` and `-00002-of-00002.gguf`,
from [Qwen's listing](https://huggingface.co/Qwen/Qwen2.5-7B-Instruct-GGUF)), which stand
side by side in the Modelfile's folder. Ollama's own page on importing a model says to name
the parts of a split model this way. Naming the first part alone does not work: `ollama create`
stops with `invalid split GGUF: … has 1 shards, expected 2`. `ollama create` (Ollama 0.40.22)
made the model from this Modelfile and the two parts of the 7B build, with `num_ctx 16384`
and the tools capability. The 14B build, in three parts, was not run with it.

```sh,untested=model,both-shells
ollama create qwen2.5-7b-instruct-16k -f Modelfile
```

The measurements used the GGUF files with their own chat template. `FROM qwen2.5:7b-instruct`
(the Ollama library's tag) gives the same weights with Ollama's template, which was not
measured; a template changes what a model returns.

### llama.cpp

`llama-server` takes the context length when it starts (`-c 16384`) and needs its chat
template with tools, which current builds enable by default (`--jinja`). With
`--parallel N` the `-c` is shared among the N slots: `-c 8192 --parallel 2` gives 4096 per
request. A context of 16 384 per request is `-c 32768 --parallel 2`, or `-c 16384 --parallel 1`.

### What `status` and `run` say about the context

Inside the same probe and its five seconds, mimlys reads the engine's context length where
the engine states it:

- **llama.cpp:** `GET /props`, the per-slot `n_ctx` (what one request gets) and `total_slots`.
- **Ollama:** `GET /api/ps`, the `context_length` of the configured model when it is loaded
  (the value in force); else `POST /api/show`, the `num_ctx` of the model's parameters; else it
  is unknown. Ollama chooses its default context when it loads the model, from the memory of
  the machine (4096 on a 16 GB GPU, more on a larger one), and `/api/show` does not report it,
  so mimlys never assumes a default.

It compares the length with what a request can need: `context_chars` at the lowest characters
per token measured for the transport in force (3.35 for `tool_calls`, 4.32 for `envelope`; see
[the report on context sizes](./maintainers/m4-report.md#7-run-b-2026-11-10-the-repair-through-native-tool-calls)),
plus `max_tokens`. With the defaults that is about 13 649 tokens in `tool_calls` and 11 504 in
`envelope`.

- `status` shows `context: <n> tokens per request (needs about <m>)`.
- Where nothing is reported: `context: unknown (needs about <m>)`; for an Ollama that has not
  yet loaded the model, `context: unknown (Ollama sets it when it loads the model; needs about <m>)`.
- When the length is below the need, one `warning:` line says what to set: `PARAMETER num_ctx`
  in the Modelfile for Ollama; `-c` for `llama-server` (with more than one slot, the whole `-c`,
  or `--parallel 1`).
- `run` and the other commands that start a task print the same line once, on standard error,
  after the probe. When the probe could not read an Ollama's context, they read `/api/ps` once
  more after the first reply from the model, when it is loaded, and warn then.

It is a warning only: the task goes on, and a request that does not fit makes the engine truncate
it or fail.

## The decision transport

`decision_transport` says how the model's decision reaches mimlys.

- **`tool_calls`** asks for it through the engine's native function calling. Every granted
  tool is offered as a function (its name with `.` written `__`, so `server.tool` is
  `server__tool`; its parameters a JSON schema generated from the tool's definition), beside
  four more: `plan`, `ask_user`, `complete` and `give_up`. The reply must carry exactly one
  structured call naming one of the functions, with one JSON object as its arguments.
- **`envelope`** asks for the decision as one JSON object written as text;
  `structured_output` applies to it only.
- **`auto`** (the default) sends one request with one function when it probes. If the engine
  accepts `tools`, the transport is `tool_calls`. If it refuses them (llama.cpp started
  without `--jinja` answers HTTP 500 `tools param requires --jinja flag`), it is `envelope`,
  and `status` shows the engine's reason beside it.

`status` always shows the transport in force, and whether the engine accepts
`parallel_tool_calls: false`, which mimlys sends where it does. `tool_calls` configured on an
engine that refuses `tools` is not replaced by the envelope: the task halts
`backend_unavailable`, and `run` and `status` give the engine's reason. The `fake` backend has
no `tool_calls` transport.

**What counts as a call.** Anything but one structured call naming one function (no call, two,
an unknown name, arguments that are not one JSON object) is `malformed`, as a reply that is not
one JSON object is in the other transport. mimlys changes nothing to make it pass: **a call
written into the reply's text is never read**, and text written beside a structured call is
neither read nor kept (`decision.received` records only its length, `text_chars`). The call then
passes the same validation as any decision (see
[Decisions, tools and observations](./reference/decisions-and-tools.md)).

**A tool that cannot be a function.** In the `tool_calls` transport an external tool is left out
when its name cannot be a function's: written with `.` as `__`, it is longer than 64 characters,
or it equals another tool's. `status` lists it in its server's `unavailable` with the reason
(`function_name_invalid`, `function_name_collision`), and the model is told once that the tool is
unavailable. The remedy is a shorter server or tool name.

**Which models return calls.** It depends on the model, not on the engine (see
[What was measured](#what-was-measured)). With `tool_calls`, a model that writes its call into
the text does not work, and mimlys does not read the text to make it. With `envelope`, the models
measured did not complete a task either.

## Is this model appropriate? `mimlys model probe`

A model that answers is not the same as a model that acts. Some models never return the
structured call mimlys reads, and a task with one of them plans for as long as its budget lasts.
`status` tells you whether the engine answers and accepts tools; **`mimlys model probe` tells
you whether the model acts**, on this machine, under the transport in force, before you wait on
a task to find out.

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

### What the probe does

The probe runs one small task against the real model, in a scope that mimlys makes for it under
the data directory (`tmp/probe-<id>/`) with one file of one line, `color: red`. The goal is fixed:
*Change the word red to blue in the file probe.txt.*

- The model has three built-in tools, `read_file`, `write_file` and `replace_in_file`, and nothing
  else: no promotion, no host tool, no server, no network, and nothing of your projects or your tasks.
- It may take at most 8 steps and 120 seconds ([LIM-E2 and LIM-E3](./maintainers/limits-and-defaults.md),
  fixed by measurement in [the report on effort levels and the probe](./maintainers/m8-report.md#5-the-fitness-probe)).
- When it ends, **mimlys reads the file itself**: the model's word that it is done is never the answer.

### The classes

| Class | What it says |
|---|---|
| `acts` | The model made the edit and said it was done, and the file was found as asked. |
| `incomplete` | It proposed an action, but did not get there. The detail says how it ended. |
| `plans_only` | It never proposed an action: it planned, asked or gave up first, or said it was done without doing anything. The detail says how it ended. |
| `no_structured_call` | Every reply was malformed. The model does not return the structured call mimlys reads; try the other `decision_transport`, or another model. |

**What counts as proposing an action** is the model's decision, not whether the call worked. A call
to a tool that mimlys refuses (a value of the wrong type, a tool that does not exist, a path outside
the workspace) is still an action proposed, so a model whose every call to `write_file` is invalid is
`incomplete`, not `plans_only`: it acts, badly. A reply that does not parse as a decision at all is
not known to be a call.

`incomplete` and `plans_only` both say how the probe ended, in the **detail**:

| Detail | How it ended |
|---|---|
| `not_finished` | It did not finish within the steps and the time, or the guards of the task (too many rejected decisions in a row, the same decision again and again) stopped it. |
| `not_verified` | It said it was done, and the file was not as asked. |
| `asked_user` | It asked you a question, and nobody answers in a probe. |
| `gave_up` | It gave up. |

### What is recorded

With each recorded class the probe records the steps it took, the model's time per step, the transport,
the model's name and the date, in `probe-results.json` in the data directory, one entry per backend
(the latest). `status` shows it as *measured on this machine on* the day, and says so when the result was
measured with another model than the one the backend names. A record whose class this release does not know
is shown by `status` as such, with its date, and the next probe of the backend replaces it.

The probe's task, its workspace and its scope are deleted when it ends, whatever the class. It writes no
event into the history of your tasks, and it never touches your projects. A probe that a crash cut short is
removed by the next command that writes.

**An engine that cannot be reached is said and not recorded.** When no reply comes from the backend, the
command says `unreachable`, exits 1, and writes nothing: the last measurement of that backend stays,
because it says what the *model* does, and whether the engine answers is what `status` shows live.
`--json` lists it under `not_measured`, with `"class": "unreachable"`. The same holds when the probe's time
runs out before a request is sent because another runtime of yours holds the engine's gate: nothing was
measured, nothing is recorded, and the command exits 1.

### Which backends, and what else to know

- **Without a name** every local backend is probed, `default` first, and the remote ones are left out: the
  command says which, and how to probe one.
- **A remote backend** is probed only when you name it (and `policy.remote_backend_allowed` is set). The
  command first says that it sends one fixed mini-task, the file of one line and the goal above, **and nothing
  of yours**. The probe's profile then says `external = true` for that one task; every other profile is unchanged.
- **It writes**, so it does not run beside another runtime of this data directory: while another process holds
  the store it is refused, with that process's id and the time it began (as is every command that writes). A
  daemon that holds the store runs the probe itself.
- **It takes the engine's gate** like a task's (`max_in_flight`). Ctrl-C ends the wait for it, or the request in
  flight, within five seconds; the probe's task and scope are deleted, no class is recorded, and one line says so.
- **A result is a measurement** of one model on one machine on one day. It is not a guarantee: a model that
  `acts` on this task may still fail yours. **The probe tells whether a model acts, never whether it finishes a
  task**, and the engine matters as much as the model. In [the report on effort levels](./maintainers/m8-report.md#5-the-fitness-probe),
  one 14B file `acts` on Ollama and on a CPU `llama-server`, yet it finished the measured task on Ollama
  only ([section 3.3](./maintainers/m8-report.md#33-llama-server-cpu-14b-instruct-the-cell-d)).
  Before you rely on a backend for long tasks, try it on one of yours.
