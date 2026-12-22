# Handoff 019e: the contract written down, its gaps closed, the removals

**Status (2026-12-22):** complete. #335 landed at `ec694f6`, #336 (019e-2 and 019e-3) at `38d0147` (review `.git-exclude/reviewed/handoff-019e/README.md`).
**RFC.** 019, decision 7 (1.0 condition 3).
**Spec.** External design §22 (the versions and the contract's page; a field that carries a vocabulary word), §18 (`conflict`'s `with`), §19.1. REQ-CFG-007 and REQ-MAIN-002 are amended.
**For.** The agent. Open one PR from `main`. Five items, one commit each where they are independent.
**Not in it:** the compatibility policy, the hidden items and the exact pins (019f). The page made here gets its policy section in 019f.

## 1. The contract's page

- **Write `docs/src/maintainers/contract.md`**, linked from the maintainers' section of `SUMMARY.md`.
- **One row per part of the contract.** Each row says:
  - what the part is;
  - where it is defined (an external-design section or a reference page);
  - its version, where it has one;
  - whether semantic versioning covers it.
- **At least these parts:**
  - the commands, flags and exit codes (§19.2, `reference/cli.md`);
  - each command's `--json` document (`cli.md`'s table) and the error object: its kinds and `detail` keys (§18);
  - the events (§17.1) and the task states, wait kinds and reasons;
  - the decision schema, the tools the model is offered, and the action, execution and observation schemas;
  - the configuration (§19.1, `reference/configuration.md`), the environment variables mimlys reads, and the data directory's place;
  - the store (`SCHEMA_VERSION`, `RECORD_VERSION`);
  - the daemon's hello and frames;
  - the registry's entries (`ENTRY_VERSION`, `DAEMON_ENTRY_VERSION`);
  - `probe-results.json` (`VERSION`);
  - the worker protocol (`PROTOCOL_VERSION`).
- **Mark as "not covered", with the reason, a part that only two processes of one release exchange:**
  - the worker protocol;
  - the daemon's frames after the hello. The hello itself is covered: it is how two versions recognise each other, §19.5.
- **Leave out the Rust crates' items.** They are 019f's.
- **A test reads the page and fails** when a version constant of the code is missing from it or is given another value. Name every `const …VERSION…: u32` of the six crates (`grep` gives ten today; `LANDLOCK_CREATE_RULESET_VERSION` is the kernel's, not ours, and is excluded by name).
  - **Mutation:** change one value on the page, and the test fails.
- If you find a part with no definition anywhere, or two definitions that disagree, **stop and ask in the request.** Do not decide it on the page.

## 2. `conflict`'s `with`

- `RuntimeError::Conflict` gains the id of **another task** that holds what was asked, and `detail()` gives it as `with`, a string.
- **Set it** at:
  - the overlapping scope, the halted fork source included (`control.rs`, the `holder_refusal` branch and the one before it);
  - LIM-X1's holder (`control.rs`, resume);
  - the probe refused for a running task (`daemon/server.rs`).
- **Leave it absent** for:
  - the conflicts of a task with itself: a step in flight, a cancel in progress, a request being applied, a step that did not end in time (`steps.rs`, `handler.rs`, `control.rs`'s cancel);
  - `StoreInUse`, which has `holder_pid`;
  - the workspace conflicts, which have `paths`.
- The messages are unchanged.
- **Tests:**
  - each of the three cases gives `detail.with` = the holder's id under `--json`, embedded and served;
  - one case of a task with itself gives no `with`;
  - **mutation:** drop `with` from the served path, and the served test fails.
- Update `cli.md` where it lists the `conflict` keys.

## 3. A field that carries a vocabulary word

- **Classify every `String` field of `EventPayload`** (`event.rs`) as one of two kinds, in a table in the request:
  - **a vocabulary:** it only ever holds words of a fixed list;
  - **free text:** a path, a server's name or version, a message.
- **The candidates I see:**
  - `task.state_changed.from` and `to` (task states);
  - `task.admission_changed.reason`;
  - `decision.rejected.reason` and `grant_kind`;
  - `execution.finished.termination`;
  - `action.finished.status` and `cause`;
  - `workspace.snapshot.reason`;
  - `workspace.promotion_failed.reason` and `error_kind`;
  - `workspace.unreadable.kind`;
  - `server.stopped.reason`;
  - `daemon.refused.reason`.
- **Read the code that writes each one,** and decide from it, not from its name. A field that also carries free words (an error's own text, an OS error's words) is free text; say so.
- **For each vocabulary:**
  - **One list.** Every writer writes from one typed list (a Rust enum with snake_case `serde` names, as every fixed vocabulary is, CLR-6), so that no other word can be written.
  - **The reader** marks a word it does not know, per external design §22 (REQ-MAIN-006), as every vocabulary is read.
  - **No byte changes:** the strings are the ones written today.
  - **History.** Read the history (`git log -S` on each word) for words an earlier release wrote and this one no longer does. Such a word **stays known when read**, never marked: a store of 0.9.0 or later reads with no mark. Name each such word in the request.
  - **The documentation:** §17.1 gives each field's words where it names the field, or cites the section that lists them (§7.4 for `termination`).
- **Tests:**
  - a store whose events hold every known word reads with no mark;
  - an unknown word in each typed field reads marked, and `task show` and `events` do not fail;
  - **mutation:** writing a word that is outside the list does not compile, or fails the test that pins the list.

## 4. The stale "provisional" marks

- **`limits.rs`:**
  - LIM-E2 and LIM-E3's doc comments say "Provisional (RFC 015)". They were fixed by the M8 report on 2026-11-25 (`limits-and-defaults.md`, status line): say so.
  - LIM-H6 says "Provisional (RFC 011 Amendment 2, settled)": it was fixed by 011c-5. Say that.
- **`limits-and-defaults.md`'s status line** calls LIM-O11 … O14 provisional, but the rows of O12, O13 and O14 say design choices. Make the line agree with the rows:
  - O11 stays provisional (RFC 013): a limit's default within its range is not covered;
  - O12 to O14 are design choices.
- **Then search** the code and the book for every other "provisional" or "until … report", and list each in the request, with what you did to it: corrected, or still true and why.
- **No test.** The request's list is the evidence.

## 5. The removals

1. **`config_version = 1` is no longer read.**
   - `CONFIG_VERSION_OLDEST` goes.
   - **A version-1 file is refused**, kind as every invalid configuration (`invalid_request`, exit 1), with one message, whatever else the file holds: `config_version = 1 is no longer read: set config_version = 2 and rename [backend] to [backends.default]`.
   - **`check`'s deprecation line goes.** Its `--json` `deprecations` stays, as an empty list: removing the key is a change of its own, and not one we announced.
   - `status` of such a file is `configuration_invalid` with the same error.
   - **Correct the texts that say "read through 0.14":**
     - `messages.rs`;
     - `config.rs`'s module comment;
     - `requirements.md` (done in the spec commit);
     - `configuration.md` (lines 14 and 213);
     - `cli.md` (line 58);
     - `upgrading.md`;
     - `external-tools.md`.
   - **Move about 100 test fixtures in 52 files to version 2.** Keep exactly one test that writes a version-1 file, and asserts the refusal and its words, embedded and through `status`.
   - **Mutation:** a version-1 file read as before fails that test.
2. **`status --json`'s `backend` is removed** (deprecated since 0.13.0, RFC 015 Amendment 1).
   - Remove it from `cli.md`'s table.
   - A test asserts the key is absent.
   - Search the tests, the book and the scripts for any reader of `.backend` in a status document, and move each to `backends`.
3. **CHANGELOG `[Unreleased]`, read your diff from line 1:**
   - under **Removed**: both items;
   - under **Added**: `conflict`'s `with`, and the contract's page;
   - under **Changed**: the vocabulary fields, "documented and typed; no byte changes".

## Return

Write the request to `.git-exclude/review-requests/019e-the-contract-written-down/README.md`. It holds:
- the diff summary per item;
- item 3's table, with the words that only an earlier release wrote;
- item 4's list;
- the mutations;
- CI on the head: every job green, with the skip lines against the baselines (not served 28, 28, 21, 25; skipped tests 0, 0, 0, 2; Rosetta and minimum Rust version 0);
- your questions, for anything item 1 found undefined or contradictory.

## After review: 019e-2 (the environment the contract names; one row per command)

**Status (2026-12-22):** landed at `38d0147` (#336) with 019e-3, below (review `.git-exclude/reviewed/handoff-019e-2/README.md`).
**From.** The review of 019e (`.git-exclude/reviewed/handoff-019e/README.md`), the request's questions 1 and 2. External design §22 is amended first: the paragraph after the list of versions.
**For.** The agent. Open a new PR from `main`.

1. **`MIMLYS_WORKER_BIN` becomes a test seam** (question 1).
   - It is read only when `debug_assertions` are on, as `MIMLYS_RUN_DIR` and `MIMLYS_PRETEND_VERSION` are. A release build always runs the `mimlys-worker` that stands beside its own executable.
   - **Why:** the contract page says the worker protocol is not covered *because* the runtime starts the worker beside it. A variable that swaps the worker in a release would make that untrue, and a variable that replaces the sandbox's own process should not be a promise kept after 1.0. Adding one later is a minor change; removing one after 1.0 is a major one.
   - **CHANGELOG, under Changed:** `MIMLYS_WORKER_BIN` is read only by debug builds (a test seam): a release runs the worker beside `mimlys`. It was named only in 0.12's changelog.
   - Remove the contract page's "see Question 1".
2. **Every environment variable, audited.** Give the table in the request:
   - **Scope:** every variable that the six crates' `src` read (`env::var`, `var_os`, a `*_ENV` constant), and every variable that mimlys **sets** for a process it starts (`MIMLYS_WORKER=1` in `mimlys-exec/src/worker.rs`, and any other).
   - **Each row:** the name; who reads or sets it; the line that gates it (`cfg!(debug_assertions)`, `#[cfg(test)]`, a feature such as `test-bins` that no release builds, or none); and its section of the book or the external design.
   - **The rule** (§22, as amended):
     - a variable that a release build reads or sets is part of the contract, and is named in the book;
     - a variable read only by a debug build, a test or an unshipped binary is a test seam, and not part of it.
   - **A variable a release build reads or sets that no page names** is a finding: name it in the request, propose whether to document it or gate it, and **do not decide it alone.**
   - The contract page's row "The environment variables" then lists the covered ones, and says in one sentence that the test seams are not covered.
3. **One `--json` row per command** (question 2).
   - The code gives `task list` rows `{task_id, goal, state, created_at, updated_at, footprint, stalled?}` (`commands/task.rs`, `list`), plus `unknown_to_this_release` as §22 says. Write that as **one** row, say where `footprint`'s keys are given, and remove the other row.
   - Remove the contract page's "see Question 2".
   - **A test** reads `cli.md`'s "JSON output" table and fails when a command is given two rows. Rows that only add to another, such as "`task show` (and `run`, …) also carry", are the exception: let the test know them by name.
   - **Mutation:** add a second `task list` row, and the test fails.
4. **CHANGELOG:** item 1's line only. Item 3 corrects a page, and changes no output.

**Answers to the other questions.**
- **(3)** `workspace.promotion_failed.error_kind` stays free text, as the branch has it. §17.1 names it an error kind (§18), and §4 already gives the rule for a kind this release does not know: it is answered `internal`, naming the word. Typing it would contradict §4, so that rule stands.
- **(4)** `external-tools.md`'s `config_version = 1` is rypsok's own file: right to leave it.
- **(5)** The section "Upgrading from 0.15.0" is written with the release (019g): right.

**Return.** `.git-exclude/review-requests/019e-2-the-environment-and-one-row/README.md`. Include:
- the diff;
- item 2's table;
- the mutation;
- CI on the head, with the skip lines against the baselines.

## After review: 019e-3 (the five variables named; on #336, before it lands)

**Status (2026-12-22):** landed at `38d0147` (#336) (review `.git-exclude/reviewed/handoff-019e-3/README.md`).
**From.** The review of 019e-2 (`.git-exclude/reviewed/handoff-019e-2/README.md`): findings F1 to F5 of the audit.
**For.** The lead, or the agent when it is back. Add the work as a third commit on **#336**: rebase it onto `main` (this commit moved it), then push once. #336 lands as one fast-forward once every job of its head is green.

**Every one of F1 to F5 is named, and none is gated or removed.** Each is either internal to one release, or a platform default that users already rely on without knowing it. Naming each says what is true, and changes no behaviour just before the freeze.

1. **F1, `MIMLYS_WORKER=1`.** Name it in the worker protocol's row of the contract page: set by the runtime for its worker, and **not covered** with that protocol. Check first that the worker does not pass it on to a guest or a host tool. If it does, say so in the request and stop.
2. **F2, `USER`, `USERNAME` and `LOGNAME`.** External design §17.1 now says what `os_user` is (this commit). Add the same to the book where the field is shown to users (`reference/storage.md`, or the page that shows `actor`), in one sentence.
3. **F3, `ProgramFiles` and `ProgramFiles(x86)` (Windows).** Name them where external design §13.3 and the Windows part of the book list what the worker may read.
4. **F4, `HOME` and `XDG_CONFIG_HOME`** (through `directories`). `configuration.md` names the configuration's default place and `~`. Say which variables decide it, for each platform, as `storage.md` does for `XDG_DATA_HOME`.
5. **F5, the temporary directory** (`TMPDIR`, or `TMP`, `TEMP` and `USERPROFILE` on Windows, through `std::env::temp_dir`). Name them in the sentence that gives the warning about a data directory under the temporary directory.
6. **The contract page's row and `contract_page.rs`'s list** take all five.
   - **Mutation:** take one of them off the page, and the test fails.
7. **CHANGELOG:** none. These are pages, and no output changes.

**CI.** I re-run nothing on #336's present head: the new commit makes a fresh run. Four macOS jobs of the last run got no runner. If that happens again, say so in the request, and I re-run them.

**Return.** `.git-exclude/review-requests/019e-3-the-five-variables-named/README.md`. Include:
- the diff;
- F1's check;
- the mutation;
- CI on the head, with the skip lines against the baselines (macOS included).
