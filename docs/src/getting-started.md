# Getting started

This page is one path, from "before you start" to a first change that mimlys made and you brought into your project. A command that is the same in a Unix shell (`sh`: Linux, macOS) and in PowerShell (Windows) is written once; where the two differ, one is under `On Linux and macOS:` and the other under `On Windows:`. CI runs this page's commands on Linux, macOS and Windows, except those that need something a test machine lacks (a download, the 7B model's files, your own machine's folders). The text before such a command says what it needs: here they are the two lines of step 5 that start `llama-server` with the 7B model's files.

The path has nine steps:

1. [Before you start](#1-before-you-start)
2. [Install](#2-install)
3. [Check](#3-check)
4. [The demo](#4-the-demo)
5. [Your model](#5-your-model)
6. [A first task](#6-a-first-task)
7. [Bringing it in](#7-bringing-it-in)
8. [Tidying up](#8-tidying-up)
9. [Next](#9-next)

## 1. Before you start

mimlys is a program that lets a language model work on your project one checked step at a time, in a private copy, and changes your own files only when you say so. It is **not** a model, a search engine or a window: you bring the model, and you work in a terminal.

You need:

- **A computer:** Linux (Intel/AMD or Arm, 64-bit, glibc 2.34 or later), macOS 11 or later (Apple silicon; the Intel archive is tested only under Rosetta 2, which runs on Apple silicon, not on an Intel Mac), or Windows (64-bit Intel/AMD). Nothing else needs installing for the ready-made archives. [Install](./install.md) has the details.
- **A terminal** you are at ease in: you copy commands and read what they print.
- **For a real task, a model on this machine:** an engine that serves it over the OpenAI-compatible API (llama.cpp's `llama-server`, or Ollama), and the memory to hold the model: the one measured on whole tasks, Qwen2.5-7B-Instruct, is a file of about 4.7 GB, with room for a 16 384-token context besides. mimlys never downloads a model. Step 5 says more, and the demo and the scripted try-out in step 6 need no model at all.

## 2. Install

Get the archive for your platform from the [releases](https://github.com/nabbisen/mimlys/releases), check it, and put `mimlys` and `mimlys-worker` side by side where your shell finds them. [Install](./install.md) has every command, the checks (a checksum, and GitHub's attestation that the file was built from this repository) and what macOS and Windows show for a program they do not know; `cargo install --locked mimlys` is the other way. Read the checks before you run the program. Neither way installs the JavaScript interpreter: step 5's `mimlys init` offers it.

## 3. Check

In a new terminal:

```sh,tested,both-shells
mimlys --version
```

```text
mimlys …
```

(The version of the release you installed.)

If the shell does not find `mimlys`, the folder you put it in is not on your `PATH`: [Install](./install.md) says how. Then ask mimlys whether a task can run now:

```sh,tested,both-shells
mimlys status
```

The first two lines answer it, and the second one gives the one step:

```text
ready: no (no model is configured: the default backend is a fake one without a script)
next: run `mimlys init`: it writes a configuration for your model
```

That is the true answer of a fresh install: nothing is wrong, there is no model yet. The rest of the output is the data directory, the configuration it found (or `built-in defaults`, with the path it looked at), and what this machine's confinement enforces.

## 4. The demo

The demo shows a whole task, with **no model, no network and nothing of yours**: a scripted decision-maker stands in for a model, and it fixes a spelling mistake in a one-line file that the demo makes for itself.

```sh,tested,both-shells
mimlys demo --yes
```

`--yes` approves for you and says so each time. Run `mimlys demo` alone, in a terminal, to be asked twice yourself: once before the write, once before the change reaches the sample project. The output tells the story in sentences between mimlys's own record of the task (the lines that begin with a time). It ends like this (the ids and paths are yours):

```text
Approval required · task 01a23475-16c1-… · step 2
Tool         write_file
Effect       workspace_write · reversible: yes · idempotent: yes
Will         create or overwrite the file "greeting.txt" in the workspace
…
[a]pprove   [r]eject (and halt: this profile's on_reject)   [h]alt (reject and halt)   [g]rant …   [v]iew (every argument in full)
> a (approved by --yes)
…
--- a/greeting.txt
+++ b/greeting.txt
@@ -1 +1 @@
-Hello, wrold!
+Hello, world!
…
The demo removed …
To use mimlys with your own model, run `mimlys init`.
```

That card is the real one, with its middle lines left out: every write a task asks you about is shown the same way, rendered by mimlys and never written by the model. The demo's profile halts the task when you reject; the `[r]eject` text on a card says what it does under the profile of the task. The write went to a private workspace; `promote` brought it into the demo's own sample project; the demo then removed its folder (`--keep` keeps it, and says where). Your project, your tasks and your configuration were never touched.

## 5. Your model

A real task needs a model that mimlys can ask for each decision, through the engine's native function calling. A model that does not return structured calls does not act. [Your model](./model.md) says which engines and models, what was measured, and what an engine needs; this step is the short path.

**Which model.** The one measured on whole tasks is Qwen2.5-7B-Instruct (Q4_K_M), and the commands below name its files. CI runs this first hour (steps 5 and 6) on every change, on Linux, macOS and Windows, with a smaller model served by `llama-server`: Qwen3-4B-Instruct-2507 at Q6_K (3.3 GB). Either result is one to repeat on your own machine, not a promise: `mimlys model probe` (below) measures yours.

**Which files, and how big.** Qwen's own [listing](https://huggingface.co/Qwen/Qwen2.5-7B-Instruct-GGUF) holds the Q4_K_M build of Qwen2.5-7B-Instruct in two parts, about 4.7 GB together: `qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf` and `qwen2.5-7b-instruct-q4_k_m-00002-of-00002.gguf`. Download both, into one folder, and keep their names. `llama-server` reads the second by itself when you name the first. Count on that much memory for the model and more for the context; the commands below use a 16 384-token context, the measured setting (at the defaults a request needs about 13 649 tokens, and `status` warns when the engine reports less). Ollama has its own way to take a model, below.

**One engine, on this machine.** Pick one:

- **llama.cpp.** Download a release of [llama.cpp](https://github.com/ggml-org/llama.cpp) for your platform and start its server with the context mimlys needs and the chat template that carries tool calls (`--jinja`). Without `--jinja`, `llama-server` refuses the structured calls and mimlys falls back to a format no measured model acted under.
- **Ollama.** Install [Ollama](https://ollama.com/download), then make a model with a 16 384-token context from a Modelfile that names the same two files; [Your model](./model.md) shows the Modelfile.

On Linux and macOS:

```sh,untested=model
llama-server -m qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf --port 8080 -c 16384 --jinja
```

On Windows:

```powershell,untested=model
llama-server.exe -m qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf --port 8080 -c 16384 --jinja
```

Leave the engine running in its own terminal. Then in another, let mimlys write the configuration:

```sh,tested=model,both-shells
mimlys init --engine llama-server --yes
```

`mimlys init` on its own asks which engine you run (`llama-server`, `ollama`, or `other`: another server on this machine, whose address you give with `--url`), offers to look for it on this machine (at the engine's usual address only: port 8080 for `llama-server`, 11434 for Ollama, or the one you give with `--url`; never beyond your machine), asks which of the models it lists to use (what it writes as `model` is the name the engine lists, for `llama-server` the file's name above, so you never type it), and offers to install the JavaScript interpreter (a download checked against a pinned hash, named before it starts). `--engine llama-server` answers the first question, and `--yes` answers the rest (look at the engine, install the interpreter, measure the model). With a terminal, `init` still asks you to confirm the model it found, or to choose among several, even with `--yes`. Without `--yes`, `init` asks everything, and without a terminal it needs the flags.

It writes `config.toml` in your configuration folder (`mimlys status` shows the path; [Configuration](./reference/configuration.md) says where it is on each system), **never overwrites or edits a file that is there**, and then measures the model. It never downloads a model.

`mimlys model probe` is that measurement on its own: one small scripted task against your model, to learn whether it **acts** on this machine (never whether it will finish a task of yours).

```sh,tested=model,both-shells
mimlys model probe
mimlys status
```

When `status` says `ready: yes`, a task can run. If it does not, [When something goes wrong](./when-something-goes-wrong.md) has the words it uses and what each asks of you.

## 6. A first task

With your model, in your own project's folder:

```sh,tested=model,both-shells
mimlys run "fix the failing test in this project" --scope .
```

mimlys copies the project (without `.git/`, `target/`, `node_modules/`, secrets and the like) into a private workspace and prints each event as it happens. **With the configuration `mimlys init` writes, a write to the private workspace asks nothing:** the workspace is private, and `promote` is where you are asked, before anything reaches your project. To be asked before each write, name the tools in your profile's `approval_tools` (the five tools that can write are `["write_file", "replace_in_file", "delete_path", "run_script", "run_wasm"]`, the last two unless their `mode` is `read_only`; [Configuration](./reference/configuration.md#profiles) has the profile). The task then stops at a write with the card you saw in the demo: press `a` to approve, `r` to reject (with the shipped profiles the model then proposes again; the card's `[r]eject` text says what it does), `v` to see every argument in full first. Nothing reaches your project yet.

The model may also ask you a question before it acts (for example for the path of the failing test). It shows as "Question from the model", with the question under it: type your answer and press Enter. A goal that names the file avoids the question, for example `"fix the failing test in tests/sum.test.js"`.

**Without a model: the same task, scripted.** To try the whole path with nothing to install, make a folder with one file that has a spelling mistake, a script of decisions that stands in for the model (one decision per step), and a configuration of its own that points at both and keeps its tasks in that folder:

On Linux and macOS:

```sh,tested
mkdir -p mimlys-tryout/project
printf 'Hello, wrold!\n' > mimlys-tryout/project/greeting.txt
cat > mimlys-tryout/script.json <<'EOF'
[
  {"decision": "plan", "steps": ["read the file", "fix it"]},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "greeting.txt"}},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello, world!\n"}, "reason": "fix the spelling"},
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
EOF
```

On Windows:

```powershell,tested
New-Item -ItemType Directory -Force mimlys-tryout\project | Out-Null
[System.IO.File]::WriteAllText("$PWD\mimlys-tryout\project\greeting.txt", "Hello, wrold!`n")
@'
[
  {"decision": "plan", "steps": ["read the file", "fix it"]},
  {"decision": "act", "tool": "read_file", "arguments": {"path": "greeting.txt"}},
  {"decision": "act", "tool": "write_file", "arguments": {"path": "greeting.txt", "content": "Hello, world!\n"}, "reason": "fix the spelling"},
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
"@ | Set-Content -Encoding ascii mimlys-tryout\try.toml
```

Now run the task, with that configuration, on that project:

On Linux and macOS:

```sh,tested
mimlys --config mimlys-tryout/try.toml run "fix the spelling in greeting.txt" --scope mimlys-tryout/project
```

On Windows:

```powershell,tested
mimlys --config mimlys-tryout\try.toml run "fix the spelling in greeting.txt" --scope mimlys-tryout\project
```

It prints its record, one line for each thing that happens, and ends with a line that names the task:

```text
…
task 01a238c8-9dde-…: completed (asserted by the model, no check configured)
```

(The configuration has no profile that asks before a write, so this run does not stop at a card: you saw one in the demo.) The file in `mimlys-tryout/project` is still `Hello, wrold!`: the change is in the task's workspace.

## 7. Bringing it in

`mimlys promote <task>` writes the task's changes into your project. It shows the difference between what the task started from and what it left, refuses if you changed one of the files in the meantime (it lists them), backs the targets up first, and asks before it writes. `promote <task> --patch` prints the patch and writes nothing; `mimlys rollback <task> --promotion <id>` puts the backup back, and asks too. These two are the commands that write to your project ([What mimlys may do](./what-mimlys-may-do.md#what-writes-to-your-project)).

`<task>` is the task's id, which the run printed and `mimlys task list` shows (a unique start of at least four characters will do). The first two lines of the block for your system find it for you, because this folder holds one task; with your own tasks, copy the id.

On Linux and macOS:

```sh,tested
config=mimlys-tryout/try.toml
task=$(mimlys --config "$config" --json task list | grep -o '"task_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
mimlys --config "$config" promote "$task" --patch
mimlys --config "$config" promote "$task" --yes
cat mimlys-tryout/project/greeting.txt
```

On Windows:

```powershell,tested
$config = 'mimlys-tryout\try.toml'
$task = @(mimlys --config $config --json task list | ConvertFrom-Json | ForEach-Object { $_ })[0].task_id
mimlys --config $config promote $task --patch
mimlys --config $config promote $task --yes
Get-Content mimlys-tryout\project\greeting.txt
```

`--yes` answers the question for you (it is also what a script needs: without a terminal, `promote` does not ask). In your own work, run `mimlys promote <task>` alone and read the diff before you answer. The last line shows the project's file, now `Hello, world!`.

To undo a promotion, `mimlys rollback <task> --promotion <id>` puts the backup back. The task's record holds the promotion's id (`task show` lists it); read it as the task's id was read, and reverse it (`--yes` answers its question, as above):

On Linux and macOS:

```sh,tested
promotion=$(mimlys --config "$config" --json task show "$task" | grep -o '"promotion_id":"[^"]*"' | head -n 1 | cut -d'"' -f4)
mimlys --config "$config" rollback "$task" --promotion "$promotion" --yes
cat mimlys-tryout/project/greeting.txt
```

On Windows:

```powershell,tested
$promotion = (mimlys --config $config --json task show $task | ConvertFrom-Json).promotions[0].promotion_id
mimlys --config $config rollback $task --promotion $promotion --yes
Get-Content mimlys-tryout\project\greeting.txt
```

The last line shows the project's file as it was, `Hello, wrold!`.

If the task is not done, or your project moved on, [How a task runs](./how-a-task-runs.md) says what a task can end as and how to continue it.

## 8. Tidying up

Nothing expires: a task keeps its workspace, its snapshots and what its tools printed until you remove them. `mimlys status --storage` shows what is stored and where; `mimlys task prune` and `mimlys task delete` remove tasks ([Storage](./reference/storage.md)). The try-out's folder holds its own data, so removing the folder removes everything of it:

On Linux and macOS:

```sh,tested
rm -rf mimlys-tryout
```

On Windows:

```powershell,tested
Remove-Item -Recurse -Force mimlys-tryout
```

**What mimlys keeps, and where.** All of it is yours to read and to delete. [Storage](./reference/storage.md) has the table of what lives where: the data directory, your configuration file and the registry of running runtimes. [Uninstalling](./uninstalling.md) names the sandbox's profile on Windows too, and says how to remove all of it, and the programs. mimlys writes in your projects only through `promote` and `rollback --promotion`.

## 9. Next

- [What mimlys may do to your machine](./what-mimlys-may-do.md): what it can read, write and run, and what it cannot.
- [How a task runs](./how-a-task-runs.md): the steps, the approvals and what a task can end as.
- [Running several tasks](./several-tasks.md), and [the daemon](./running-as-a-daemon.md) that serves them from any terminal.
- [When something goes wrong](./when-something-goes-wrong.md), [Upgrading](./upgrading.md), [Uninstalling](./uninstalling.md), and the [words used in this book](./glossary.md).
- For your own tools and configuration: [Configuration](./reference/configuration.md), [Command line](./reference/cli.md).
