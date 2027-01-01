# RFC 022 — The program held to its decisions

**Status.** Accepted 2026-12-31, on the owner's word: "Accepted as recommended. However, verify carefully each of them matches the concept(s) and the goal(s) of the project. Also, verify carefully each of them matches my fundamental philosophy." and, on the plan, "Authorized." It follows the owner's audit of the whole documentation at 0.17.1 (2026-12-31), which found places where the program does less than an accepted decision says. [RFC 021](../done/021-the-documentation.md) Amendment 3 takes what that audit found in the pages; this RFC takes the program.
**Touches.** `mimlys-core` (the approval card, the context, the policy's profile, the quota at the step boundary, the store's consistency check, a promotion's reversal), `mimlys-model` (the request's deadline), `mimlys` (`check`, `status`, the start, the demo's clean-up on Windows), `mimlys-exec` (the worker's end on Linux, the clause states on Linux); the pages each change describes.
**Release.** 0.17.2, a patch, for every decision that changes no part the contract covers. A decision that would change one is held for 0.18 and says so. Handoffs 022a to 022d. **Amendment 1** (2026-12-31, the owner's answers): what the model reads from your project's files, and a running task under an edited profile (022b items 11 and 12). **Amendment 2** (2027-01-01, the owner's answers): where the links left out of a new workspace are said, and the budget row of the consistency check (022b items 13 and 14; decisions 9 and 10 as amended).

## Summary

The audit read every page against the code of 0.17.1. Most of what the pages promise, the program does. In a few places it does less than a decision that was accepted and never withdrawn:
- the approval card does not tell you what it removed;
- the dependency step's card does not name its network;
- a resumed task's model is not told that it was away;
- a model time limit above ten minutes is ignored;
- the workspace's file-count and file-size limits are not checked as the task runs;
- three smaller rules are not kept.

Each decision below holds the program to the decision it already had, unless the owner chose to change the decision.

## Motivation

[RFC 021](../done/021-the-documentation.md) made the pages say what the program does. Where the program fell short of a decision, its decision 1 meant the work should stop at that point and ask. It did not always stop. The owner's audit then read the pages against the code and the decisions together.

The owner's philosophy is clean, safe, secure, robust, and no user confusion. A rule that is written but not kept fails all of these: the reader trusts a protection that is not there. So each point is settled one way: the program keeps the rule, or the rule changes by a decision recorded here.

## Decision

Each decision was checked against the project's principles (requirements §2: P1 to P10, CLR-1 to CLR-13), against the README's promise ("the model proposes, mimlys decides"), and against the contract. The contract has been frozen since 0.16.0, so a fix that changes a covered part waits for a minor release.

### 1. The approval card says what it changed (REQ-APR-003, THR-21, CLR-11)

The card removes control, invisible and bidirectional characters from what it quotes, and discards the count (`approval.rs:56, 309, 317`). It says when it removed some: the value they were removed from is followed by how many, in words, inside the same line. No line is added, so no shape of `pending_approval.rendered` changes. Handoff 022a.

### 2. The dependency step's card names its network (REQ-SEC-006, THR-35)

A dependency step runs with the network and no bounded destination. Its card reads "run the host tool … under confinement" (`approval.rs:212`), like any host tool's. The requirement says the approval names it as such. The card names the step as the dependency step and says that it reaches the network with no bounded destination. Handoff 022a.

### 3. The profile key `promote` is retired (the owner's decision of 2026-12-31)

The key never had an effect: `Profile.promote` is set by the loader and read nowhere. Promotion is your command under any profile, always shown and asked. The model cannot promote (REQ-SEC-015).
- The field goes from the program's profile.
- The loader still accepts the key, so every file loads.
- `mimlys check` says, when a file sets it, that it has no effect.
- A later minor release may remove the key, announced.

The pages are RFC 021 Amendment 3's. Handoff 022b.

### 4. A list you write is said to replace the shipped one (CLR-1, CLR-9)

`[policy.exclusions] secrets` and `materialize` replace the shipped lists whole (`config.rs:979-984`). Writing one pattern of your own drops `.env`, `*.pem`, `.ssh/` and the rest, and nothing says so.
- `mimlys check` and `mimlys status` name the shipped entries that a written list leaves out, and say how to keep them. The note is in the text only; a `--json` field would be an addition, so it waits for 0.18.
- The rule is written where the keys are described (RFC 021 Amendment 3).
- Adding `.npmrc`, `.netrc` and `credentials.*` to the shipped `secrets` list changes a covered default. It waits for 0.18.

Handoff 022b.

### 5. A resumed task's model is told (REQ-TASK-005, RFC 007 decision 3)

"Resumption shall add a runtime notice to the next context." Nothing does today.
- The next context after a task is resumed carries one runtime notice. It says what happened since the model last acted: paused and resumed; halted, with its reason, and resumed; recovered after a crash, with the outcome; or its workspace rolled back to a snapshot.
- It is runtime text in a runtime segment, never inside an observation, and external design §15 names the segment.
- If it needs a new value in a covered vocabulary, it waits for 0.18, and the handoff says so before any code.

Handoff 022b.

### 6. A model time limit is honoured to its range (CLR-3)

`timeout_ms` may be set up to 3 600 000 (configuration page; limits register). But the step loop caps every request at LIM-M1's 600 000 ms first (`loop_.rs:700`), and the adapter takes the smaller (`openai.rs:1157`). A slow local model times out at ten minutes, with no message. The deadline becomes `timeout_ms`, bounded by the task's remaining time, and LIM-M1 is its default. Handoff 022b.

### 7. The workspace's limits hold as the task runs (REQ-WS-008)

"LIM-W1, LIM-W2 and LIM-W3 shall be enforced at write time by built-in tools and at step boundaries for executions; a breach halts the task with `workspace_quota`." Only LIM-W1 is checked at the boundary. LIM-W2 (file count) and LIM-W3 (file size) are checked there too, with the same halt. Handoff 022b.

### 8. A store from a newer release is not "a defect of mimlys" (REQ-CLI-010, CLR-13)

The error is reported with the kind `internal`, which tells the person to report a bug (`app.rs:233, 848-851`; pinned by `tests/read_only.rs:385`). The person can fix it by using the newer release. The kind becomes `unavailable`, and the message names the release that wrote the store. Handoff 022b.

### 9. Links left out of a new workspace are said (REQ-WS-005, CLR-11)

When a workspace is made, links that are not copied are counted, and the count is discarded (`control.rs:667`). The notice the design names (`symlink_omitted`) is given. Handoff 022b. *Amended by decision 19: where and how it is given.*

### 10. The store's consistency check keeps its rows (external design §21.3, RFC 004)

RFC 021's work rewrote CONS-03 to CONS-08 to what `integrity.rs` checks. The rows of 0.17.0 are the rule again:
- every succeeded execution belongs to an authorized action;
- a rollback references a verified snapshot;
- a halted task's over-budget counter has its matching halt reason.

A start whose check fails refuses to run, so each row is added only after every writer is shown to keep it, and a store written by 0.17.1 is shown to pass. Handoff 022b. *Amended by decision 20: the third row.*

### 11. A promotion's reversal follows the chain of links (REQ-WS-005)

A restore and a promotion resolve a link's chain before judging it. A promotion's reversal judges the link as written (`snapshot.rs:1289`, `target_inside_root`). It resolves the chain too (`target_resolves_inside_root`). The links come from the backup of your own project, so this is hardening. Handoff 022b.

### 12. `status` says block sharing only where the copy uses it (P10, CLR-1)

A task's working copy is made with `std::io::copy` (`mimlys/src/workspace.rs:427`), which shares blocks on Linux only. `status --storage` says `yes` for APFS and ReFS (`storage.rs:46-48`), and the Storage page says those copies take no extra space.
- `status` says what the copy does on each platform.
- The pages say block sharing is Linux's.
- Whether macOS and Windows clone is measured (decision 16).

Handoff 022c.

### 13. Windows: a data directory's sandbox profile does not outlive it (REQ-CONF-008)

Each data directory has its own AppContainer profile (`app.rs:901`, `confine/windows.rs:595`). Every `mimlys demo` and every data directory you try leaves one behind, and neither the demo nor `toolchain revoke --all` removes them, though three pages say clean-up is complete. The demo removes what it made, and `revoke --all` finds every profile mimlys made. Handoff 022c.

### 14. Linux: a host tool's processes end when the runtime does (clause K)

On the `subreaper` rung, a worker that loses its runtime returns at the end of its input without ending the tool it ran (`worker_main.rs:496-500`). The dependency step's worker has no record for the next start to find (`app.rs:957`). The worker ends its tool's tree when its input ends, and the next start can find what a dependency step left. Read first; this was found by reading, not by running. Handoff 022c.

### 15. Linux: clause F is reported by what it lacks (P10)

Below Landlock ABI 6 (kernels before 6.12), the abstract-socket scope is dropped as best effort (`confine/linux.rs:739-745`). The ruleset is then "partially enforced", and clause F reads `best_effort (landlock_partial)` (`:188-192`). Unless `accept_best_effort` names F, the tier is `core`. Ubuntu 24.04 and Debian 12 ship such kernels.
- If the seccomp guard refuses Unix sockets there (the test `req_conf_005_unix_sockets_are_refused_below_landlock_abi_9` says it does), F is whole and is reported enforced, naming both primitives.
- If not, the report stays, and the pages say what such a kernel gives.
- Settled on a real kernel below 6.12 before any change.

Handoff 022c.

### 16. Measured before the owner decides

Four questions have a right answer that depends on a cost not yet known. Each is measured, and the result goes to the owner with options. Nothing is changed by the measurement. Handoff 022d.
1. **Snapshot coverage** (RFC 006 decision 1: "excluded paths never appear"). Snapshots today cover what LIM-W4 and LIM-W5 exclude, build outputs included. The time and storage that excluding them would save on real projects, and what a rollback would then no longer undo.
2. **Confining an MCP server.** A tool server runs with your rights; RFC 014 accepted that, and RFC 021 Amendment 3 says so on the pages. The cost of running it under the host tool's confinement on each platform, with the network it needs.
3. **A snapshot around the dependency step.** P6 says every write action has a snapshot before it, and the dependency step writes the workspace (`npm ci`, a lock file). Its effect is `external_read`, so none is taken (`loop_.rs:2343`). The time and storage on real projects.
4. **Cloning on macOS and Windows** (decision 12). What `std::fs::copy`, `clonefile` or a block-clone call would need: permissions, errors, and the filesystems each supports.

## Compatibility

- **No covered part changes in 0.17.2.** Decisions 1 and 2 change the words inside a card's lines, not their shape. Decision 3 removes a field that nothing read; the key is still accepted. Decision 8 corrects an error's kind to what REQ-CLI-010 has always required, and is listed under "Fixed". Decision 12 corrects a value that was false.
- **Held for 0.18:** the `--json` form of decision 4's note and its three default patterns, and anything a handoff finds would change a covered part. Each is announced in the changelog.
- **A store written by 0.17.1** opens under 0.17.2 (decision 10 shows it).

## Phases

1. **The architect's commit:** this RFC, RFC 021 Amendment 3, and the handoffs 021e, 021f and 022a to 022d.
2. **022a and 022b**, beside 021e (the pages) and 021f (the checks). 022a is small, and goes first.
3. **022c**, which needs a Linux kernel below 6.12 and a Windows machine.
4. **022d**, the measurements, reported to the architect.
5. **Then the owner is asked** whether 0.17.2 is released, with what it carries.

## Not in this RFC

- **A change the owner has not decided.** The measurements of decision 16 come back as questions.
- **The pages that need no change of the program.** They are RFC 021 Amendment 3's.
- **1.0.** No release is planned as 1.0; the owner decides when.

## Amendment 1 (2026-12-31, the owner's answers)

The two points this RFC left open were reviewed against the owner's philosophy (clean, safe, secure, robust, no user confusion) and decided: "Accepted as recommended."

### 17. What the model reads from your project's files (REQ-CTX-008)

What a built-in tool reads from the workspace (`read_file`, `list_dir`, `search_files`) reaches the model without any cleaning today. Results from a tool server and the streams of scripts and host tools are cleaned (`observation.rs`, `mimlys-mcp`).

REQ-CTX-008 removes every control, zero-width, bidirectional, tag and other default-ignorable character from external text. Applied to your own files, that would damage ordinary text:
- the zero-width joiner and non-joiner of Persian, Arabic and the Indic scripts;
- the variation selectors of emoji;
- the ideographic variation selectors (U+E0100 to U+E01EF) that Japanese uses for the variants of names;
- the byte-order mark and the form feed.

A model that writes such a file back would carry the loss into your project, and an exact `replace_in_file` would stop matching.

**Decision:**
- From your project's files, the model's copy loses **only the tag characters** (U+E0000 to U+E007F), with the notice CLR-11 asks for (`characters_removed`).
- Tag characters are the one invisible channel that carries text to a model which a person cannot see. They have no place in ordinary text; their one standard use, three subdivision flags, becomes a plain flag.
- Every other character reaches the model exactly as it is in the file. Nothing is changed for those characters, so no notice is given for them.
- The other external text (a tool server's results, a script's or a host tool's streams, the reason and arguments on a card) keeps REQ-CTX-008's full rule.
- REQ-CTX-008 gains one sentence for workspace content.

Handoff 022b, item 11.

### 18. A running task under an edited profile (REQ-CAP-010)

An edited configuration takes effect when the runtime starts again: a daemon refuses a client whose configuration differs (`daemon/server.rs:408`; REQ-CFG-005). A running task then follows its profile as it is now (`loop_.rs:2774`). REQ-CAP-010 says "a changed policy applies to new tasks".

**Considered:**
- **Pinning the profile at creation** would stop a profile you tighten (an `approval_tools` entry added, `external` turned off) from reaching the task already running, when it matters most.
- **Applying only what tightens** would run a task under a mix of two profiles that nobody wrote, and would need a judgement of "tighter" for every key.

**Decision:**
- A running task follows its profile as configured when it resumes, in both directions. A loosening reaches it only after you edited the file and started again, which is your own act.
- A task records the policy hash it began under (`task.rs:375`). When a task resumes and the policy differs, `run`, `resume` and `status` say, in one line of text, that it now follows the configuration as it is, and under which profile.
- REQ-CAP-010 says so. Its "a reduced ceiling applies to running tasks at their next step boundary by revoking the excess" stands.
- Text output only, so no covered part changes.

Handoff 022b, item 12.


## Amendment 2 (2027-01-01, the owner's answers)

Handoff 022b stopped rightly on two points: where decision 9's notice can be given, and whether decision 10's third row is kept by every writer. The owner asked for both to be reviewed again against the code and the owner's philosophy ("Review them carefully with my fundamental philosophy."), and decided: "Proceed on the next."

### 19. Where a link left out of a new workspace is said (REQ-WS-005, CLR-11; amends decision 9)

**What holds.** A link whose target lies outside your project is not copied into the task's workspace, and a promotion refuses to write over that link in your project. Both are safe. But nobody is told: the model finds no file there and says "not found", and you do not know why.

**What was found.**
- The workspace is made when the task is created, before any step. No observation exists then to carry `symlink_omitted`.
- A record that lasts already exists: `workspaces/<task>/workspace.json` (`workspace.rs:246-251`, `:656-664`), with the count `symlinks_omitted`. The contract covers the store and the data directory's place, not this file. It is read without refusing unknown fields, so a field added with a default reads under older and newer releases alike.
- The paths are already gathered for a fork (`report.links_omitted`, `snapshot.rs:598`). A new workspace only counts them (`workspace.rs:609-660`), and the runtime drops the count (`control.rs:667`).

**Considered.**
- **Keeping the paths in memory only** loses them if the runtime stops before the task's first step: a notice that sometimes vanishes is a new confusion.
- **Doing it all in 0.18** leaves the confusion for a release, when only a `--json` field needs a minor release.
- **Saying nothing** leaves the model and the person never told.

**Decision.**
- When a workspace is made (a new task's copy, and a fork's), the paths of the links left out are kept in `workspace.json` beside the count: at most 20 named, the first in path order; the count always.
- **The model is told** in the task's first context, in segment 8, as a labelled segment of its own, `<<feedback kind="links_omitted">>`. Its body is JSON: the runtime's one sentence, the count, and the paths.
  - The paths are data, as every labelled segment's body is, and never the runtime's own words. Each is cleaned as text from the workspace is (decision 17) and redacted as an observation is.
  - It is given until the model's first finished step, and not again. A restart before that step gives it still, since it is read from the record.
- **Only the link's own path inside the project is said, never its target,** which can name a place outside the project.
- **You are told** by one line when the task is made (`run` and `task new`, a fork included) and in `task show`: how many links were left out, their paths (at most 20), and that their targets lie outside the project.
- The `symlink_omitted` notice stays in the observation vocabulary, which is covered; nothing sends it, as before. External design §8 says so, and §14.2 and §15.1 say where the links are said.
- The `--json` form (a field of `task show --json`) is an addition to a covered document, and waits for 0.18.

Handoff 022b, item 13.

### 20. The consistency check's budget row (external design §21.3, CONS-08; amends decision 10)

**Decision 10's third row cannot be kept.** It said "a halted task's over-budget counter has its matching halt reason". A step applies the budget counters, but writes the budget's halt only while the task is still running (`loop_.rs`, `finish_step_after`). A step that halts for a reason decided inside it (`unknown_outcome`; `approval_rejected` under `on_reject = "halt"`; `workspace_unreadable`) can leave a counter at or over its budget, with its own reason.

Making the budget's reason win would no longer show `unknown_outcome` ("it may or may not have taken effect"), the one thing a person most needs to know after that step. Recording both reasons would change covered records, for little worth.

**The row as 0.17.1 checks it may not be kept either.** 0.17.1 refuses a counter over its budget unless the task is halted or ended (`mimlys-persist/src/integrity.rs:182-193`). Reading the consecutive counters, this path appears open:
1. a task halts `budget_rejections`, its counter at the budget (`step.rs:296-300`);
2. it is resumed: a resume refuses only a passed deadline and a spent step budget (`task.rs:880-888`), and keeps the consecutive counters;
3. its next step is a rejection: the counter goes one over its budget, and the task halts again;
4. it is resumed again, and is now running, one over its budget;
5. if mimlys stops while it runs, the next start refuses the store (`app.rs:1116`).

The failures and the identical decisions are the same. That would be mimlys refusing a store it wrote itself. The path is read in the code, not yet run.

**Decision.**
- **The reason you are shown is the step's own.** A budget's reason never replaces another.
- **First, a test runs the path.** If it cannot be reached, the test stays as the proof, the row stays as 0.17.1 checks it, and nothing else in this decision is done.
- **If it is reached:**
  - the consecutive counters are held within their budgets where they are written: a step never raises one above its budget (the halt still comes when it reaches it), and a resume sets one that is above its budget to its budget. As today, the next rejection, failure or identical decision after a resume halts the task at once, and a success resets the counter;
  - so a counter never reads "4 of 3";
  - CONS-08 keeps what every writer keeps: the step counter is within its budget unless the task is halted or ended. A consecutive counter above its budget is not refused, because 0.17.1 may have written one in a running task, and a store that release wrote must open;
  - the CHANGELOG says it under "Fixed".
- The task record keeps its fields; only a value is held in range. No covered part changes.

Handoff 022b, item 14.

### Compatibility, for this amendment

- **No covered part changes in 0.17.2.** `workspace.json` is not covered; the context's segments are not covered; the check's rows are the external design's.
- **Held for 0.18:** the `--json` field for the links left out (decision 19).
