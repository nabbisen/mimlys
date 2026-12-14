# RFC 018 — The first hour

**Status.** Implemented in 0.15.0 (milestone M10: decisions 1 to 10 are delivered by handoffs 018a to 018g, on Linux, macOS and Windows, and the walk-through of decision 10 is done: by the architect, on Linux in full with a real model, on macOS and Windows by reading; its entries were fixed by 018f-6). Accepted 2026-11-30, by the owner (the scope of 0.15, `.git-exclude/reviewed/scope-0.15/README.md`, and the owner's answers of the same day). Written by the architect from its review of a new user's first hour (`.git-exclude/reviewed/newcomer-guides-2026-11-30/README.md`), which the owner asked for ("Are the guides for new users and installation kind and easy enough?") and judged a first answer of it "not sufficient at all".
**Touches.** `mimlys` (error kinds, the messages a person reads, `status`'s headline, `--help`, two new commands `init` and `demo`); the release workflow (ready-made binaries); the book (published, rewritten for a newcomer); the repository (`SECURITY.md`, `CONTRIBUTING.md`, issue and pull-request templates); requirements §2.1 and §21; external design §18 and §19.2.
**Release.** 0.15.0, before the release that prepares 1.0, because it changes the command-line contract that release freezes.

## Summary

**The goal.** A person who has never used mimlys can, from the README alone, on Linux, macOS or Windows:
- install it,
- see it work without a model,
- connect their own model and learn whether it acts,
- understand what mimlys may do to their machine,
- get out of trouble,
- and leave cleanly.

**Nothing they read misleads them.** Some of what misleads a newcomer today is the product itself, not its pages: errors that are the user's to fix are reported as mimlys's own defect. That is fixed first, because the error kinds are part of the contract.

## Motivation

The review ran 0.14.0 in an empty home and read the README and the book as a newcomer would. What it found:

- **A user's mistake reported as a defect.** `run` with no configuration, an engine that does not answer, and a probe that measured nothing each print `error (internal)`. External design §18 defines `internal` as "a runtime defect". `AppError::Io` is classed `internal` whatever it carries, in 83 constructions.
- **Help and status that are untrue or unhelpful.** `--help` says the daemon is for Linux and macOS (Windows has had it since 0.14). A fresh `status` is 25 lines with no word on whether a task can run, and calls the fake backend `unreachable`. The engine-down message omits its URL.
- **Messages that speak in design ids.** 74 messages carry ids (`LIM-X5`, `RFC 011`), often in place of the setting the user would change (CLR-5).
- **Source only, with unstated needs:** Rust 1.97+, a C compiler, a long build.
- **No way to see it work** without writing two files by hand.
- **Model setup left to the user,** with a configuration written by hand at a per-platform path.
- **No page for trust, for trouble, or for leaving.** On Windows, leaving without `toolchain revoke --all` leaves mimlys's permissions on the user's directories.
- **No `SECURITY.md`,** and the book is not published.

## Decision

1. **Error kinds are true (ED §18, amended).**
   - **`internal` is a runtime defect and nothing else.** A setting the user must give or fix is `invalid_request`. A backend, engine or download that does not answer is `unavailable`, with its `component`.
   - **The error type makes the choice unavoidable:** no construction falls into `internal` by default.
   - **Every changed kind is listed in the CHANGELOG** for scripts.
2. **A message to a person (CLR-13, new).**
   - **Plain words come first.** Where the user can change something, the message names the setting (`admission_slots`), not the register's id. An id appears only after the words, if at all.
   - **A message names the path or URL it concerns,** and gives one next step.
3. **`status` opens with a headline (REQ-CLI-010, new; ED §19.2).**
   - **The text:** `ready: yes`, or `ready: no (<why>)`, then `next: <one step>`.
   - **The same in `--json`:** `ready`, `reason`, `next`, additive.
   - **The first run:** with no configuration, `run`, `check` and `status` say where mimlys looked.
4. **`--help` is true on every platform,** with a short "Start here" and examples for the main commands.
5. **`mimlys demo` (REQ-CLI-011, new).**
   - **It is in the primary binary,** because its purpose is to prove that this installation works: the same `mimlys`, `mimlys-worker`, store, workspace and approval card.
   - **It is isolated:**
     - its own store and its own sample project under `<data_dir>/demo/<id>/`, never the user's project, tasks or configuration;
     - always embedded;
     - no model, interpreter or network;
     - only the built-in file tools.
   - **What it shows:** a plan, a read, the real approval card for a write, completion, `promote --patch`, and a promotion into its own sample. Then it says what happened, and removes its directory (`--keep` keeps it, and says where).
   - **Without a terminal** it stops at the approval and says so. `--yes` approves for the user and says that it did. *[2026-12-02, handoff 018b]* It stops **before anything is made**, not at the approval: a demo left waiting in a store of its own could not be continued, so it would only leave a directory behind (external design §19.6).
   - **Its surface:** `mimlys demo [--yes] [--keep]`, kept this small because 1.0 freezes it.
6. **`mimlys init` (REQ-CLI-012, new).**
   - **It writes a commented `config_version = 2` file** at the platform's path (or `--config FILE`), creating the folder with the user's permissions only.
   - **It never overwrites or edits a file.** One that exists is named, with `mimlys check`.
   - **It asks:**
     - for the engine;
     - whether to look for one, on loopback only, at llama-server's port 8080 and Ollama's 11434;
     - which listed model to use;
     - whether to install the JavaScript interpreter (a verified download, named before it starts).
   - **Then it runs `model probe`** and says what it found: acts or not, never "will finish".
   - **For scripts:** flags (`--engine`, `--url`, `--model`, `--yes`). Without a terminal and without them, it writes the commented template and says what to edit.
   - **It never downloads a model.**
7. **Ready-made binaries.**
   - **The targets** are what CI tests: Linux x86_64 and aarch64 (glibc, built on the oldest runner CI uses, and the floor stated), Windows x86_64, macOS arm64, and macOS x86_64 labelled "tested under Rosetta 2 only".
     *Refined 2026-12-02 (external design §22.1):* Linux is built on the oldest Ubuntu runner GitHub offers (`ubuntu-22.04`, glibc 2.35), not on CI's `ubuntu-latest` (2.39), so that Ubuntu 22.04 and Debian 12 run it. Each archive is smoke-tested on its own build runner by `mimlys demo --yes`. The workflow makes a draft release, which the architect publishes.
   - **Each archive holds** `mimlys` and `mimlys-worker`, with `LICENSE`, `NOTICE` and `README`.
   - **How they are built:** by a workflow from the tag, `--locked`. Its actions are pinned by commit hash. The job holds no secret but its OIDC token.
   - **The workflow refuses a tag the owner did not sign:** it checks the tag's signature against the owner's key, pinned by fingerprint in the repository. **The owner's signed tag is the human approval, and CI automates everything after it.**
   - **What a user checks:** `SHA256SUMS`, and GitHub's build attestation for each archive (`gh attestation verify`), which binds it to this repository's workflow and the tag's commit.
   - **No separate signature of the checksums** (the owner's question "CI automation available?"). Automating one would put the owner's private key in CI, which must never hold it; the signed tag gives the same assurance with no step added.
   - **The workflow runs on every pull request that touches it,** without publishing, so a tag is never its first run.
   - **No paid signing** (the owner's decision): no macOS notarization, no Windows code signing. The Install page says exactly what macOS and Windows show for an unsigned program, and asks the user to verify the attestation first. A free signing programme for open-source projects may be looked at for 1.0.
   - **Never an update by itself,** and no `curl | sh`. `cargo install` remains.
8. **The book, published, and rewritten for a newcomer.**
   - **Publishing** (the owner's answer: publishing need not wait for a release tag):
     - **one GitHub Pages site,** rebuilt on every push to `main` and at every release tag;
     - **the root holds the book of the latest release,** so that what a user reads matches what they install;
     - **`/dev/` holds the book of `main`,** under a banner that says it describes the development version, not a release;
     - **every page says its version.**
     - **The workflow:** actions pinned by hash, `mdbook` pinned with its checksum, `pages: write` in the deploy job alone.
   - **The README:** what mimlys is and is not, what you need per platform, four steps (install, `demo`, `init`, a first task), and links. **The upgrade history moves out** to a book page, "Upgrading".
   - **Getting started as one path:**
     1. before you start;
     2. install;
     3. check;
     4. the demo;
     5. your model (which file, its size and memory, llama.cpp or Ollama per platform, `--jinja` and the context, `init`, `model probe`);
     6. a first task;
     7. bringing it in;
     8. tidying up;
     9. next.
   - **New pages:**
     - "What mimlys may do to your machine";
     - "When something goes wrong", in the words mimlys prints;
     - "Uninstalling", per platform, **with Windows's `toolchain revoke --all` first**;
     - "Upgrading";
     - "Running several tasks", rewritten with the daemon;
     - a glossary for users.
   - **PowerShell beside `sh`** for every command a user types.
   - **Each platform's limits** where they matter, not on the first page.
   - **Every block a newcomer copies is tested** in CI on the three platforms (REQ-CLI-007's tested examples, and 1.0's condition 4 begun).
9. **The project's face.**
   - **`SECURITY.md`,** using GitHub's private vulnerability reporting (turned on 2026-11-30, with the owner's authorization).
   - **`CONTRIBUTING.md`:** contributions are accepted, under the Developer Certificate of Origin (`Signed-off-by`), with no CLA; Apache-2.0, inbound = outbound. Every change is reviewed by the architect, and history stays linear.
   - **Templates:** issues (a bug asks for `mimlys --version`, the platform and `mimlys status --json`) and pull requests.
10. **The walk-through** (amended 2026-12-13: the owner's decision was "the owner, perhaps", scope 0.15 §1; this decision had made it a duty).
    - **Before the tag,** the architect follows the README and the book alone, from nothing to a first real task: on Linux in full, in a clean environment with a real model engine; on macOS and Windows by reading every variant of every step against what the program does. The owner may walk any platform too; nothing waits for it.
    - **Two lists are written down:** every stumble, and every place where something the page did not say was used.
    - **The architect turns each entry** into a fix or a stated limit. What no one walked on a real machine (the system's warning for an unsigned program downloaded in a browser, on macOS and Windows) is stated in the release notes.
    - **Already covered by machine, and not walked again:** each archive unpacks and runs `--version` and the demo on its platform (the release workflow's smoke test); the book's `tested` blocks run on the three systems.

## Compatibility

- **Unchanged:** the store's schema (4), `config_version` (2), the daemon's frame version (1), the event schema.
- **Changed for scripts:** errors that said `internal` and were not a defect now say `invalid_request` or `unavailable`.
- **Additive:** `status --json` gains `ready`, `reason`, `next`, and there are two new commands.

## Phases

| Handoff | What |
|---|---|
| 018a | Decisions 1 to 4: words that are true |
| 018b | Decisions 5 and 6: `demo` and `init` (the first run and `--help`'s "Start here" then name them) |
| 018c | Decision 7: the binaries |
| 018d | Decision 8: the book (and `init`'s template then cites the book's address, not the repository's; the Install page names each archive's floor, glibc 2.34 and macOS 11, and "tidying up" names what mimlys writes outside its data directory, §22.1) |
| 018e | Decision 9: the project's face |
| 018f | The release candidate, and the walk-through of decision 10 (it sets `RELEASE_RUSTC` to its green CI run's compiler; the release workflow's tag path is first run on a pre-release tag the owner signs, e.g. `0.15.0-rc.1`, its draft deleted after: proposed, the owner decides then; and from the review of 018c-2: the floors step fails closed on an OS it does not know and on a Windows binary in which it finds no DLL name, e.g. no `kernel32.dll`, and its glibc limit equals the floor the book states, 2.34) |

## Not in this RFC

- **The 1.0 conditions,** the removal of `config_version` 1 and of `status --json`'s `backend`, and the items carried from 0.14: they belong to the release that prepares 1.0.
- **Paid signing.**
- **An installer, a package for a distribution's manager, or an update channel.**
