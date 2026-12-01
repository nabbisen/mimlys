# Handoff 018a — Words that are true (release 0.15, phase 1)

**Status (2026-12-01): items 1 to 6 landed at `e972904`** (`.git-exclude/reviewed/handoff-018a/README.md`); **018a-4 landed at `60b9de9`** (`.git-exclude/reviewed/handoff-018a-4/README.md`); **018a-5 landed at `a7e363b`** (`.git-exclude/reviewed/handoff-018a-5/README.md`). **018a is done.**

**RFC.** [RFC 018](../../accepted/018-the-first-hour.md), decisions 1 to 4. **From.** The scope of 0.15 (`ROADMAP.md`, "Release 0.15"), authorized by the owner on 2026-11-30.

**Specification** (amended before this handoff):
- **CLR-13** (requirements §2.1): a message to a person.
- **REQ-CLI-010:** readiness and the first run.
- **External design §18:** the rows `invalid_request`, `unavailable` and `internal`.
- **External design §19.2:** the paragraph "`status`'s headline".

**Purpose.** A newcomer's first errors today say `error (internal)`, which tells them, and any script, that mimlys is broken, when the fix is theirs to make. `status` never says whether a task can run, and `--help` is untrue on Windows. This handoff makes what mimlys says true and useful. It comes first because the error kinds are part of the contract that the release that prepares 1.0 freezes.

**Embargo:** none.

## Today

As found on `main` at `2173639` (0.14.0), by running the binary in an empty home; check them on today's `main`.

- **`AppError::kind`** (`crates/mimlys/src/app.rs:100-130`) classes every `AppError::Io` and `AppError::Partial` as `internal`. There are 83 constructions of `AppError::Io` in `crates/mimlys/src`.
- **Three a newcomer meets first:**
  - **`Backend::ready`** (`backends.rs:473-483`) raises `AppError::Io` for a fake backend without a script. `run` with no configuration prints `error (internal): no backend to decide with: …`, exit 1.
  - **An engine that does not answer** at a task's creation prints `error (internal): backend \`default\` does not answer (transport); no task was created. Start its engine, or fix \`[backends.default]\``. It says `(transport)`, not the URL (`messages.rs:1150-1160`, `level_backend_unreachable`).
  - **`model probe` with its engine down** ends `error (internal): not measured: default` (`commands/model.rs:150`, `AppError::Partial`).
- **`status` and `check` say `configuration: built-in defaults (no file found)`** without the path (`messages.rs:74`).
- **The fake backend without a script is shown `unreachable`** (`messages.rs:531`, the `(false, _)` arm), though it has no URL.
- **`--help` says the daemon serves "over a socket (Linux and macOS)"** (`main.rs:223`). Windows has had it since 014d.
- **74 lines of `messages.rs` carry a design id,** for example `admission (LIM-X5 = {} taken by {by})` and `excluded … (never promoted: LIM-W4, LIM-W5)`.

## Items

1. **Error kinds (ED §18; REQ-CLI-010).**
   - **Make the kind a choice at every construction.** For example, split `AppError::Io { detail }` into variants that carry their kind, or give it a `kind` field with no default. The shape is yours; the rule is that a new construction cannot become `internal` without saying so. The same goes for `AppError::Partial`.
   - **Class every construction:**
     - a setting the person must give or fix is `invalid_request`;
     - a backend, engine or download that does not answer is `unavailable`, with `detail.component`, one of the four words §18 allows;
     - a real fault (a failed write, a store that cannot be read) stays `internal`.
   - **The review request carries a table of every construction:** file and line, the kind chosen, and one line of why. A case that fits none goes back as a question, not a new kind.
   - **Exit codes are unchanged** (REQ-CLI-001).
2. **Messages a person reads (CLR-13).**
   - **Go through `messages.rs` and its submodules once.** Where a design id stands for a setting the person can change, name the setting first and keep the id only after the words, if at all. For example: `waiting for a free slot: 2 of 2 (admission_slots) taken by runtimes 4242, 4343`.
   - **Where a path or URL is involved, name it;** the engine-down message names the URL it tried.
   - **Every error gives one next step.**
   - **Do not change** an event's recorded field, a `--json` field name or a fixed vocabulary: this is wording only.
   - **The review request lists each message changed,** before and after.
3. **`status`'s headline (REQ-CLI-010; ED §19.2).**
   - **The lines:** `ready:` first, then `next:`.
   - **`--json`:** `ready`, `reason`, `next`.
   - **The five reasons, decided in the order §19.2 gives.** In served mode, the daemon's view.
   - **`next` names only commands that exist in this handoff.** For `no_backend`, it says to configure a model and names the configuration's path and the book's page; 018b changes it to `mimlys init`.
   - **The fake backend without a script says `no script`,** never `unreachable`.
4. **The first run (REQ-CLI-010).** `check`, `status`, and a command that needs a backend and finds no configuration file, each name the path they looked at: `configuration: built-in defaults (no file at <path>)`, and on Windows the `%APPDATA%` path as resolved.
5. **`--help` true on every platform.**
   - **Read every command's and argument's help text** against what 0.14.0 does on Linux, macOS and Windows, and correct each that is not. The daemon's line comes first.
   - **"Start here" and the examples are 018b's**, once `demo` and `init` exist.
6. **The book and the CHANGELOG.**
   - **Every message the book quotes and this handoff changes** is updated: `docs/src/**`, the README, and the tested blocks.
   - **The CHANGELOG's Unreleased section:**
     - each kind that changed (scripts read `kind`);
     - the three new `status --json` fields;
     - that messages were reworded (no field changed).

## Tests

- **REQ-CLI-010, the kinds:**
  - a test per changed kind, at least the three of "Today";
  - a test that a real I/O fault (a store that cannot be read) still says `internal`;
  - the kinds pinned in `--json` (`error.kind`).
- **REQ-CLI-010, the headline,** in an empty home (`HOME`, `XDG_*`, `APPDATA`/`LOCALAPPDATA` set to a scratch directory):
  - `ready: no`, `reason: no_backend`, with the path named, without a configuration;
  - `backend_unavailable` naming the URL, with a backend on a closed loopback port;
  - `model_not_listed` naming the models listed, with a stub engine that lists another model (the existing stand-in engines in the tests);
  - `ready: yes` with a fake backend and its script;
  - `configuration_invalid`;
  - `store_in_use`;
  - each on the three platforms, and served where the suite runs served.
- **CLR-13:** a test that no message a person reads carries a register id before its words. A unit test over the message functions with typical arguments is enough; a test that scans source text is not.

## Mutations

Run each, and report what fails:
1. classing a fake backend without a script `internal` again;
2. dropping the URL from the engine-down message;
3. taking `backend_unavailable` before `no_backend` in the headline's order;
4. reporting `ready: yes` when the store is held by another embedded runtime.

## Return

- **The review request** at `.git-exclude/review-requests/018a-words-that-are-true/README.md`, citing RFC 018 and the specification above.
- **What it holds:**
  - the kinds table (item 1);
  - the messages before and after (item 2);
  - `status`'s output in an empty home, embedded and served, before and after, on each platform CI runs;
  - the mutations' results;
  - CI's run with every skip counted against its baseline.
- **Open PRs and branches** named, with why each is open (the common rules).

## After review: 018a-4

**Status (2026-12-01): done** (landed at `60b9de9`). The review answered the request's seven questions; the answers are in the specification (external design §18 and §19.2, CLR-13, amended with this section). Each item is small, and each makes a word true that 018a left untrue for want of a decision.

1. **A daemon a client cannot use is `unavailable`, `component: "daemon"`** (§18's fifth word). This covers a daemon that does not answer, a connection lost and not made again, a refused request, and a daemon of another version, configuration or secret. The sites are the rows of question 2 in the kinds table: `daemon/command.rs`'s `io`, `daemon/transport.rs:122, 174, 233`, `main.rs:809`. Each message names `mimlys daemon restart` or `mimlys daemon status`. **What the daemon process itself fails at** (a socket that cannot be bound, a registry that cannot be written) **stays `internal`.**
2. **A place mimlys refuses on purpose is `denied`,** with `detail.reason: "untrusted_place"` and `detail.path` (§18).
   - **The sites:**
     - Windows's ownership check (`mimlys-exec` `confine/windows/acl.rs`, `check_owner`);
     - the link where mimlys's own directory must be (`app.rs:611`);
     - the daemon's own checks of its registry directory and its socket (`daemon/server.rs:1113`, `:1150`).
   - **Recognized by its type, never by its text,** as `dacl_wait::Refusal` is in `data_dir_error`: a typed refusal carried through the `io::Error`.
   - **Any other deliberate refusal of a place** that you find goes in the same class; list it in the request.
3. **Every `internal` error's text ends, once, with what to do** (§18's sentence). The renderer adds it, not each message, so a new `internal` cannot forget it. **Text only:** `--json`'s `message` is unchanged, and `kind` already says it.
4. **A report of its own carries the error object** (§18's new paragraph): `model probe`, `task prune`, `toolchain revoke --all` and `status` of a configuration that does not load. Each exits 1 with `error: {kind, message, detail}` beside its report. This is additive: no field of a report changes.
5. **`status`'s sixth reason, `daemon_differs`** (§19.2), between `model_not_listed` and `store_in_use`: a daemon serves this data directory and would refuse this client's state-changing requests (version, configuration or secret). `next` is `mimlys daemon restart`. Find it the way `daemon status` finds "your configuration file differs" and the hello finds a version; **no new reply.**
6. **Words:**
   - **The `next` of `configuration_invalid`** says "as the error below says" in `--json` too, where nothing is below. Write one sentence true in both: "correct `<path>` as the error says".
   - **A downloaded interpreter whose hash differs** says plainly that the file downloaded is not the build this release pins (its SHA-256 differs), that **nothing was installed**, and the next step. It stays `unavailable`/`download`: the answer to question 7.
   - **`TooLarge`** says its bound in bytes in words, with LIM-S5 only after them, if at all.

**Answers to the other questions:**
- **1 (`configuration_invalid`):** right as done, apart from item 6's wording.
- **6 (`Component::ToolProvider`):** right; it is §18's word, kept.

**Tests:** one per item, with each kind and `detail` pinned in `--json`. Item 2 needs a test per platform that it runs on. Item 5 needs:
- a served test with a daemon started on another configuration, which is `daemon_differs`;
- the same with the file restored, which is not `daemon_differs`.

**Mutations:**
1. the daemon's lost connection classed `internal` again;
2. the ownership refusal recognized by its text (change the text and see the test fail);
3. the internal tail written twice, or not at all;
4. `daemon_differs` decided after `store_in_use`.

**Book and CHANGELOG:** the kinds that changed again (`daemon`, `denied`), the error object on reports, the sixth reason; the CLI page's headline section.

## After review: 018a-5

**Status (2026-12-02): done** (landed at `a7e363b`). These are the answers to 018a-4's six questions, written into external design §18 (the rows `denied` and `unavailable`), plus one test that the review's mutation found missing.

**The rule behind the answers:**
- **A refusal that mimlys makes on purpose, for safety, is `denied`,** and a restart does not change it.
- **`unavailable`/`daemon` is what a restart or a wait can help.**

1. **A peer of another account** (`SocketError::Peer`: another account's daemon, or a server that took the pipe's name) is **`denied`, `reason: "untrusted_peer"`**, not `unavailable`. Its message says that a process of another account is at this daemon's address and that mimlys will not talk to it, names the account where the system gives it, and **does not offer `mimlys daemon restart`**, which cannot help. (Question 1.)
2. **A daemon's refusals of its own tree and of a peer without a process id** (`own_tree`, `no_peer_pid`) **stay `denied`,** as they were before 018a-4. Their `reason` is the one `daemon.refused` records, and they carry no `daemon restart` / `daemon status` pair. Take them out of item 1's sites. (Question 2.)
3. **`PathTooLong`** is **`invalid_request`**: its remedy is the person's (a shorter runtime directory), so it takes no internal tail. (Question 3.)
4. **The kind crosses the connection.**
   - **What:** a daemon's error answer to a request (`ProbeFailure::Other`, `ToolchainFailure::Other`, and any other answer that carries an `AppError` as words) carries `kind` and `component` beside its words. The client rebuilds the error with that kind; it never reads the kind from the words.
   - **It is additive within frame version 1:** a client and a daemon of different releases already refuse each other. Add a field with a default for the words-only case, and say what the default is.
   - (Question 4.)
5. **A daemon that did not start** (`daemon start`, or an on-demand start) **says the kind its own process gave.** For example, `invalid_request` for a configuration it could not load, or `denied` for an untrusted place. The kind is carried as a field through the channel the start already reads, never parsed from the child's text. It is `unavailable`/`daemon` only when the process ended without saying one. **If the channel carries only text today, say so in the request with what a field would take, before you build it.** (Question 5.)
6. **`status` in served mode leaving out "this file differs"** is right: the headline says it. (Question 6; no change.)
7. **The test the review's mutation found missing.** With `status` blind to a changed secret (the `Secret` arm of `daemon::command::difference` returning `None`), every test passed. Add a served test through the binary:
   - **a daemon started with a secret's variable set to one value, and `status` run with another:** `daemon_differs`, naming the reference and never either value, in text and `--json`;
   - **the same variable restored:** ready.

**Tests:** one per item, each kind and `reason` pinned in `--json`. Items 1 and 5 on each platform where they can run (item 1 on Windows: a pipe held by another account is not easy to make on a runner. If it cannot be made, a unit test of the classification, with the reason in the request).

**Mutations:**
1. `untrusted_peer` offered `daemon restart`;
2. the kind read from the words on the client;
3. a daemon start's kind replaced by `unavailable`;
4. the `Secret` arm returning `None`: the review's own mutation, which must now be killed.

**Book and CHANGELOG:** the kinds that changed (`untrusted_peer`; `own_tree` and `no_peer_pid` back to `denied`; `PathTooLong`); the start's kind.
