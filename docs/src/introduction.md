# mimlys

mimlys is a local AI-agent execution and safety runtime. A model proposes one decision at a time; mimlys checks it against a fixed schema, the task's grants and its budgets, runs the action inside explicit boundaries (a WASM sandbox, a confined worker, a private workspace), records every step durably, and lets you see and control all of it. **Nothing touches your own files except a promotion you approve.**

You bring the model, on your own machine; mimlys is not a model, a search engine or a window. It is written in Rust and runs on Linux, macOS and Windows.

**Every page of this book says at its top which version it describes**: `mimlys <version>` is the book of the latest release, and the pages under `/dev/` describe the development version, under a banner that says so. Read the one that matches what you installed.

This book has three parts:

- **New users:** one path from "before you start" to a first change in your own project, with commands for a Unix shell and for PowerShell, and what you need to know to trust it, leave it, and get out of trouble.
- **Integrators:** the decision schema, the tools and observations, the configuration, and the command line.
- **Maintainers:** the requirements, the external design, the limits, the threat register and the glossary. These are the source of truth for every design decision and every test.

**Start with [Getting started](./getting-started.md).**

To report a vulnerability, privately, read [SECURITY.md](https://github.com/nabbisen/mimlys/blob/main/SECURITY.md). To report a bug or offer a change, read [CONTRIBUTING.md](https://github.com/nabbisen/mimlys/blob/main/CONTRIBUTING.md).
