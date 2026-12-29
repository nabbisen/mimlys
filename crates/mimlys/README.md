# mimlys

**A local AI-agent execution and safety runtime: the model proposes, mimlys decides.** mimlys lets a language model that runs on your own machine work on a task one checked step at a time: every decision is validated against a fixed schema, the task's grants and its budgets before anything runs, and generated code runs in a WebAssembly sandbox with no network. A task works on a private copy of your project, and a change reaches your own files only when you approve a promotion (or its rollback); you bring the model (llama.cpp or Ollama) and work in a terminal.

## Install

`cargo install mimlys --locked` installs two programs, `mimlys` and `mimlys-worker`, together; keep them side by side. It needs a Rust toolchain (1.97 or later) and a C compiler. Then `mimlys interpreters install javascript` installs the JavaScript interpreter that `run_script` uses (a pinned build, checked against its SHA-256 before it is stored); the demo does not need it. Ready-made archives for Linux, macOS and Windows, with checksums and attestations, are on the [releases page](https://github.com/nabbisen/mimlys/releases).

`mimlys demo` shows a task from start to finish with no model, and `mimlys init` writes a configuration for the model you run.

## Links

- The book, with the whole path from the first minute: <https://nabbisen.github.io/mimlys/>
- The releases and the changelog: <https://github.com/nabbisen/mimlys/releases>
- The repository: <https://github.com/nabbisen/mimlys>
- To report a vulnerability, privately: <https://github.com/nabbisen/mimlys/blob/main/SECURITY.md>

This crate is the command line of the mimlys program, not a library: its Rust items may change in any release. Apache-2.0.
