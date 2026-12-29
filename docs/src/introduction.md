# mimlys

mimlys is a local AI-agent execution and safety runtime. A model proposes one decision at a time; mimlys checks it against a fixed schema, the task's grants and its budgets, runs the action inside explicit boundaries (a WASM sandbox, a confined worker, a private workspace), records every step durably, and lets you see and control all of it. **Your own files change only through a promotion you approve, or the reversal of one: each asks first** ([what writes to your project](./what-mimlys-may-do.md)).

You bring the model, on your own machine; mimlys is not a model, a search engine or a window. It is written in Rust and runs on Linux, macOS and Windows.

**Every page of this book says at its top which version it describes**: `mimlys <version>` is the book of the latest release, and the pages under `/dev/` describe the development version, under a banner that says so. Read the one that matches what you installed.

This book has four parts:

- **Using mimlys:** one path from "before you start" to a first change in your own project, with commands for a Unix shell and for PowerShell; your model; what mimlys may do to your machine; how a task runs, several tasks and the daemon; where things are stored; what to do when something goes wrong; upgrading and uninstalling; and the words the book uses.
- **Reference:** the command line, the configuration, the decision schema with the tools and observations, the external and host tools, and the contract: what a script or an integration may rely on.
- **Design:** for maintainers. The architecture, the requirements, the external design, the limits, the threat register, the repository's guards and the maintainers' glossary. They are the source of truth for every design decision and every test.
- **Reports:** six measurements made while mimlys was built. Each is a record of what was measured, when and on which release; it is not kept up to date.

**Start with [Getting started](./getting-started.md).**

To report a vulnerability, privately, read [SECURITY.md](https://github.com/nabbisen/mimlys/blob/main/SECURITY.md). To report a bug or offer a change, read [CONTRIBUTING.md](https://github.com/nabbisen/mimlys/blob/main/CONTRIBUTING.md).
