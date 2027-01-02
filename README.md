# mimlys

[![CI](https://github.com/nabbisen/mimlys/actions/workflows/ci.yml/badge.svg)](https://github.com/nabbisen/mimlys/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](./LICENSE)

**A local AI-agent execution and safety runtime: the model proposes, mimlys decides.**

## What it is, and is not

mimlys lets a language model that runs **on your own machine** work on a task one checked step at a time. Every decision is validated against a fixed schema, the task's explicit grants and its budgets before anything runs. Generated code runs in a WebAssembly sandbox with no network; files change only in a private copy of your project, with a snapshot before every write; **your own files change only through a promotion you approve, or the reversal of one: each asks first**. Every step is recorded, every stop has a reason, and a crash never replays an irreversible action.

That holds for everything the model does through mimlys's own tools and sandbox. A tool server you declare (such as rypsok) is your own program and runs with your rights, as any program you start does: [What mimlys may do to your machine](https://nabbisen.github.io/mimlys/what-mimlys-may-do.html#tool-servers-run-with-your-rights) says what mimlys controls there and what it does not.

mimlys is **not** a model, a search engine, an installer or a window: you bring the model (llama.cpp or Ollama), and you work in a terminal. Search is served by [rypsok](https://github.com/nabbisen/rypsok), an independent project, through the Model Context Protocol.

## What you need

| | Linux | macOS | Windows |
|---|---|---|---|
| **System** | Intel/AMD or Arm, 64-bit, glibc 2.34 or later | 11 or later (Intel: tested under Rosetta 2 only) | 64-bit Intel/AMD; nothing more to install |
| **For a real task** | a model served on this machine by llama.cpp or Ollama; the one measured on whole tasks is a file of about 4.7 GB (CI runs the first hour with Qwen3-4B-Instruct-2507 at Q6_K, 3.3 GB) | the same | the same |
| **For the demo** | nothing: it needs no model | the same | the same |

## Four steps

**1. Install.** Take the archive for your platform from the [releases](https://github.com/nabbisen/mimlys/releases), check it against `SHA256SUMS` and with `gh attestation verify`, and put `mimlys` and `mimlys-worker` side by side on your `PATH`. macOS and Windows warn of a program that is not signed; [Install](https://nabbisen.github.io/mimlys/install.html) says what they show and how to go on. Or build it, and install the JavaScript interpreter that `run_script` uses (the archives do not hold it either: `mimlys init` in step 3 offers it):

```sh,untested=install,both-shells
cargo install mimlys --locked
mimlys interpreters install javascript
```

**2. See it work, with no model.** The demo fixes a spelling mistake in a sample file of its own, from the plan to the real approval card to a promotion, and touches nothing of yours:

```sh,tested,both-shells
mimlys demo --yes
```

(Run `mimlys demo` alone, in a terminal, to be asked twice yourself.)

**3. Connect your model.** With your engine running on this machine, `mimlys init` writes a configuration for it, never overwriting a file, and measures whether the model acts:

```sh,tested=model,both-shells
mimlys init --engine llama-server --yes
```

(`--yes` answers the questions for you: look at the engine, install the interpreter, measure the model. With a terminal, `init` still asks you to confirm the model it found, or to choose one, even with `--yes`. Without `--yes`, `mimlys init` asks all the questions, and which engine you run: `llama-server`, `ollama`, or `other` (another server on this machine), or none yet.)

**4. A first task.** In your project's folder:

```sh,tested=model,both-shells
mimlys run "fix the failing test in this project" --scope .
```

The task works on a private copy and prints every event. With the configuration `init` writes, a write to the copy asks nothing: nothing reaches your project until you run `mimlys promote <task>`, which shows the diff, backs your files up and asks before it writes.

## Read on

The book is published at **<https://nabbisen.github.io/mimlys/>**: the root is the book of the latest release, `/dev/` that of `main`, and every page says its version.

- **Using mimlys:** [Getting started](https://nabbisen.github.io/mimlys/getting-started.html) (the whole path, in nine steps, for Linux, macOS and Windows), [Install](https://nabbisen.github.io/mimlys/install.html), [Your model](https://nabbisen.github.io/mimlys/model.html), [What mimlys may do to your machine](https://nabbisen.github.io/mimlys/what-mimlys-may-do.html), [When something goes wrong](https://nabbisen.github.io/mimlys/when-something-goes-wrong.html), [Upgrading](https://nabbisen.github.io/mimlys/upgrading.html) and [Uninstalling](https://nabbisen.github.io/mimlys/uninstalling.html).
- **Reference:** the [command line](https://nabbisen.github.io/mimlys/reference/cli.html), the [configuration](https://nabbisen.github.io/mimlys/reference/configuration.html) and [the contract](https://nabbisen.github.io/mimlys/maintainers/contract.html).
- **Design,** in this repository: the [requirements](./docs/src/maintainers/requirements.md), the [external design](./docs/src/maintainers/external-design.md) and the [threat register](./docs/src/maintainers/threat-register.md).
- **Reports,** in this repository: [M4](./docs/src/maintainers/m4-report.md), [M6a](./docs/src/maintainers/m6a-report.md), [M6b](./docs/src/maintainers/m6b-report.md), [M6c](./docs/src/maintainers/m6c-report.md), [M7b](./docs/src/maintainers/m7b-report.md) and [M8](./docs/src/maintainers/m8-report.md): what was measured, when and on which release.
- Also here: the [book's sources](./docs/src/introduction.md), the [RFCs](./rfcs/README.md), the [roadmap](./ROADMAP.md) and the [changelog](./CHANGELOG.md).
- To report a vulnerability, privately: [SECURITY.md](./SECURITY.md). To report a bug or offer a change: [CONTRIBUTING.md](./CONTRIBUTING.md).

## Design notes

- Model output is an untrusted proposal; the runtime is the authority.
- No grant, no operation; grants never exceed the administrator's ceiling and never widen.
- Authorization comes before any filesystem access, so a refusal never reveals what exists.
- Effects are declared once (`workspace_write`, `host_write`, `external_read`, …) and approval, rollback and recovery derive from them.
- The approval screen is rendered by the runtime, never written by the model.
- Unknown outcomes are a state, not a guess.

## License

Apache-2.0. See [LICENSE](./LICENSE) and [NOTICE](./NOTICE).
