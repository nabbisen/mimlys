# Handoff 018b — `mimlys demo` and `mimlys init` (release 0.15, phase 2)

**Status (2026-12-02): ready.**

**RFC.** [RFC 018](../../accepted/018-the-first-hour.md), decisions 5 and 6, with the note of 2026-12-02 on decision 5. **From.** The scope of 0.15 (`ROADMAP.md`, "Release 0.15"), authorized by the owner on 2026-11-30.

**Specification** (written before this handoff):
- **REQ-CLI-011** (the demonstration) and **REQ-CLI-012** (the first configuration);
- **external design §19.6,** whole: the source of truth for every behaviour below;
- **§19.2's headline**, whose `next` for `no_backend` now names `mimlys init`.

**Purpose.** A newcomer sees mimlys work in a minute without a model, and gets a configuration for their own model without writing TOML by hand. Both commands become contract at 1.0, so their surface is small and every word they print is a promise.

**Embargo:** none.

## Today

These are as found on `main` at `a7e363b`; check them.

- **There is no `demo` or `init` command.**
- **`readiness::configure_a_model`** (018a) names the configuration's path and the book's page, as the step for `no_backend`.
- **The fake backend reads its decisions from a file** (`backends.<name>.script`, `config.rs`). A profile's `approval_tools` asks before a tool.
- **`model probe`'s code** (`commands/model.rs`, `probe/run.rs`) runs the fitness probe; `interpreters install` (`commands/interpreters.rs`) downloads and verifies.
- **`status` already reads the engine's context against the need** (`context_tokens`, `context_needed_tokens`; `messages.rs`, the backend line).

## Items

1. **`mimlys demo`,** exactly as §19.6 says.
   - **Build it from what exists:** a generated `config.toml`, script and sample project, then the ordinary path of `run`, the approval card and `promote`, so that the demo proves the real code. Not a second implementation of any of them.
   - **The sentence before each step** is the demo's own words (`messages.rs`). What follows each sentence is what mimlys prints for any task.
2. **`mimlys init`,** exactly as §19.6 says.
   - **Looking for an engine:**
     - **reuse the backend's listing:** the probe's `listed_models`, within LIM-M4;
     - **the loopback check:** the same rule that decides `locality = "local"` (REQ-SEC-010);
     - **the file's creation:** create-new, never truncate.
   - **The interpreter and the probe** are the existing commands' code, called, not copied.
   - **The commented template** is one constant, and a test parses it and runs `check` on it. Write it with both the person and `mimlys check` in mind.
3. **The names** (§19.6, "What names them"):
   - **the headline's `next`** for `no_backend`;
   - **the first run's error,** naming `init` and `demo`;
   - **`--help`'s "Start here"** and the examples.
4. **The book's command page** (`reference/cli.md`): the two commands, their flags, their `--json` documents. The newcomer's pages are 018d's; do not rewrite Getting started here.
5. **The CHANGELOG:** two new commands; the headline's `next`; `--help`.

## Tests

**On all three platforms unless said:**

- **REQ-CLI-011, the demo:**
  - `demo --yes`, in text and `--json`: the outcome, the patch, the promotion into its own `project/`, the directory removed;
  - `--keep`: the directory kept, and its commands work with its `--config`;
  - refused without a terminal and without `--yes`, **with nothing made**;
  - **the person's store untouched:** a person's store with a task in it, and the demo leaves `task list` as it was;
  - **the person's configuration not used:** a configuration whose engine does not answer, and the demo still works;
  - a demo directory left by a killed demo is removed by the next;
  - with a daemon running for the person's data directory, the demo works embedded and the daemon does not see it.
- **REQ-CLI-012, `init`:**
  - **with flags against a stand-in engine on loopback.** Give `--url` a stand-in's port. The two default ports cannot be bound in CI, so add a debug-only seam for them if you need one, gated as `MIMLYS_DAEMON_START_FAILS_AS` is;
  - **the file:** written once, and a second `init` refused with the file unchanged (compare bytes);
  - **a non-loopback `--url`:** refused, with nothing written;
  - **several models and no `--model`, without a terminal:** refused, naming them;
  - **"none yet"** (no flags, no terminal): the template, which `check` accepts;
  - **`--yes`:** the interpreter (a stand-in download, as the download tests do) and the probe (a scripted stand-in);
  - **a context below the need:** said, with how to raise it;
  - **`--json`:** every field;
  - **on Unix,** the file's mode 0600.
- **REQ-CLI-010, the names:** the headline's `next` is `mimlys init` with no file, and the path with one. The first run's error names both commands. `--help` shows "Start here".

## Mutations

Run each, and report what fails:
1. the demo writing its task into the person's store;
2. `init` overwriting an existing file;
3. `init` accepting a LAN address;
4. `--yes` not saying that it approved.

## Return

- **The review request** at `.git-exclude/review-requests/018b-demo-and-init/README.md`, citing RFC 018 and §19.6.
- **What it holds:**
  - **the demo's whole output,** text and `--json`, from a runner of each platform, because the words are the point;
  - **`init`'s output** for each path (detected, not reached, none yet, refused);
  - **the template file;**
  - **the mutations' results;**
  - **CI's run,** with every skip counted against its baseline (tests not run through the daemon: 26, 26, 19 and 23).
- **A design defect goes back as a question,** not a local redesign. Two questions are expected and welcome:
  - whether a step of §19.6 cannot be built from the existing paths;
  - whether a sentence of the demo would mislead.
