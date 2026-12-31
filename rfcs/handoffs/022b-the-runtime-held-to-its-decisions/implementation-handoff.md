# Handoff 022b: the runtime held to its decisions

**Status.** Open (2026-12-31). [RFC 022](../../accepted/022-the-program-held-to-its-decisions.md) decisions 3 to 11, and Amendment 1's decisions 17 and 18 (items 11 and 12, added 2026-12-31).
**Base.** `main` at the commit that carries this handoff.
**After 022a,** or beside it: they touch different files, except the CHANGELOG.

## The rule of this handoff

Each item names the decision that holds, what the code does today, and what changes. Read the code at the lines given first. Line numbers are those of `0.17.1`.
- If the code already does what an item asks, or the item is wrong, stop on that item and say so; it is reported, not done.
- If an item cannot be done without changing a part the contract covers (`docs/src/maintainers/contract.md`), stop on it before writing code, and say what would change: that part waits for 0.18.

Each item is its own commit, with its test named by its requirement.

## Items

1. **The profile key `promote` is retired** (RFC 022 decision 3; the owner's decision).
   - `Profile.promote` (`crates/mimlys-core/src/policy.rs:174`) is set by the loader (`crates/mimlys/src/config.rs:1037-1038`) and read nowhere. `promote_workspace` checks only the task's state (`runtime/control.rs:777-790`).
   - Remove the field. The loader still accepts `promote` in a profile, so every file loads.
   - `mimlys check` prints one line when a file sets it: the key has no effect, and promotion is your command under any profile, always shown and asked.
   - `promote_not_allowed` stays in the rejection vocabulary (it is covered), and nothing sends it.
   - **Tests:** a file that sets `promote = false` and one that sets `promote = true` both load. `check` notes each. A task under `read_only` can be promoted by the user, with the diff shown and the question asked, as under `workspace`.
2. **A list you write is said to replace the shipped one** (decision 4).
   - `[policy.exclusions] secrets` and `materialize` replace the shipped lists whole (`config.rs:979-984`). Writing `secrets = ["*.p12"]` drops `.env`, `*.pem`, `.ssh/` and the rest, so those files enter every workspace, where the model reads them. A `materialize` list without `.git/` lets a promotion carry `.git/hooks` into the project.
   - `mimlys check` and `mimlys status` (text) name the shipped entries that a written list leaves out. For example: `your secrets list replaces the shipped one; these shipped patterns no longer apply: .env, *.pem, … (add them to your list to keep them)`. The same for `materialize`.
   - Nothing is printed by the other commands, so a deliberate choice is not repeated at every run.
   - No `--json` field is added in this release (it would be an addition to a covered document). Say in the request where it would go in 0.18.
   - **Tests:** each list written with and without the shipped entries; the note's presence and its list.
3. **A resumed task's model is told** (decision 5; REQ-TASK-005: "Resumption shall add a runtime notice to the next context"; RFC 007 decision 3).
   - Nothing adds one today: there is no such notice kind in `observation.rs`, and nothing in `runtime/context.rs` or `loop_.rs`.
   - **First, before code:**
     - Read external design §15 (context assembly) and say where a runtime notice of this kind belongs: a runtime segment, never inside an observation (CLR-10, P7).
     - Say whether it needs a new value in a covered vocabulary. The decision schema, the action and observation schemas and the events are covered; the context's segments are not. If it does, stop and report.
   - The notice says what happened since the model last acted, in one or two plain sentences of the runtime's own:
     - paused and resumed;
     - halted (with the halt's reason) and resumed;
     - recovered after a crash (with the outcome of the action that was in flight);
     - its workspace rolled back to a snapshot (which one).

     It is given once, in the next context after the resumption, and is not repeated.
   - External design §15 names the segment and what it says.
   - **Tests:** one for each case, by the context the model receives. A task never paused gets no notice.
4. **A model time limit is honoured to its range** (decision 6; CLR-3).
   - `timeout_ms` may be up to 3 600 000 (`limits-and-defaults.md:156`, `configuration.md:54`).
   - The step loop sets the request's deadline to `LIM_M1_REQUEST_MS.min(remaining)` (`runtime/loop_.rs:700`), and the adapter takes the smaller of that and `timeout_ms` (`crates/mimlys-model/src/openai.rs:1157`). So above 600 000 the key has no effect, and a slow local model times out at ten minutes with no message.
   - The deadline becomes the backend's `timeout_ms`, bounded by the task's remaining time, with LIM-M1 as its default when the key is not set.
   - Read every adapter, Ollama's included, and the fitness probe's request, and say what each does.
   - The limits register says LIM-M1 is the default of `timeout_ms`.
   - **Tests:** with `timeout_ms` above 600 000, the request's deadline is that value, bounded by the task's; without it, 600 000.
5. **The workspace's limits hold as the task runs** (decision 7; REQ-WS-008: "LIM-W1, LIM-W2 and LIM-W3 shall be enforced at write time by built-in tools and at step boundaries for executions; a breach halts the task with `workspace_quota`").
   - Read where LIM-W1 is checked at the boundary (`loop_.rs:446`, `:2599`; `workspace.rs:401-410`, `:740-744`), and where the built-in tools check the three at write time.
   - Check LIM-W2 (file count) and LIM-W3 (file size) at the same boundary, with the same halt and the same `halt_detail` form.
   - The walk is the one LIM-W1 already makes. Say if it is not, and what a second walk would cost.
   - **Tests:** an execution that leaves more files than LIM-W2, and one that leaves a file larger than LIM-W3, each halt `workspace_quota` at the boundary.
6. **A store from a newer release is not "a defect of mimlys"** (decision 8; REQ-CLI-010: "Every error a person can fix shall carry the kind `invalid_request` or `unavailable`, never `internal`"; CLR-13).
   - `app.rs:233` and `:848-851` report a store whose schema is newer than this release's as `internal`, which tells the person to report a bug. `tests/read_only.rs:385` pins that.
   - The kind becomes `unavailable`, and the message says that a newer release wrote the store, which release if the store records it, and that it reads with that release or a later one.
   - External design §18 and §22 agree. The CHANGELOG lists it under "Fixed".
   - **Tests:** the test at `read_only.rs:385` asserts the new kind, and a writing command's open does too.
7. **Links left out of a new workspace are said** (decision 9; REQ-WS-005).
   - When a workspace is made, links that are not copied are counted, and the count is discarded (`runtime/control.rs:667`).
   - Read where external design §14 says the `symlink_omitted` notice is given, and give it there. The notice kind exists (`observation.rs`, `Notice::SymlinkOmitted`).
   - **Tests:** a project with a link that is left out gives the notice, once.
8. **The store's consistency check keeps its rows** (decision 10; external design §21.3 as written at 0.17.0, commit `1ab0b16`).
   - The rows of 0.17.0 are the rule again:
     - every succeeded execution belongs to an authorized action;
     - a rollback references a verified snapshot;
     - a halted task's over-budget counter has its matching halt reason.
   - `integrity.rs:60-250` checks less. Its comment says rollbacks are checked, but only promotion backups are.
   - A start whose check fails refuses to run. So before each row is added:
     - read every writer of the records it ties together, and show that each keeps it;
     - test that a store written by 0.17.1, with every kind of task in it (completed, halted on each budget, rolled back, promoted, recovered), passes.
   - If a writer does not keep a row, stop on it and report: a store a user has must never be refused for a rule the program itself broke.
   - §21.3 gets its rows back as they were written.
9. **A promotion's reversal follows the chain of links** (decision 11; REQ-WS-005).
   - The reversal judges a link with `target_inside_root` (`crates/mimlys/src/workspace/snapshot.rs:1289`), the lexical test. A restore and a promotion use `target_resolves_inside_root` (`crates/mimlys-core/src/snapshot.rs:230`, `:298`). Use the resolving test.
   - **Tests:** a backup link whose chain leaves the project is refused on reversal, as on restore.
10. **The pages and the record.**
    - Each item's page changes with it: the configuration page for 1 and 2; external design §15 for 3; the register for 4; §18 and §22 for 6; §21.3 for 8.
    - The CHANGELOG, under the next release's section, gets one line for each item: "Fixed" for 4 to 9, "Changed" for 1 (the key accepted and without effect, as it always was), "Added" for 2's note.

## After the owner's answers (RFC 022 Amendment 1)

11. **What the model reads from your project's files loses only the tag characters** (decision 17; REQ-CTX-008, CLR-11).
    - Today a built-in tool's payload (`read_file`, `list_dir`, `search_files`) is redacted for secrets (`observation.rs:394-411`), and no character is removed. Results from a tool server are cleaned by `bound::clean` (`mimlys-mcp/src/tools.rs:418`), and the streams of scripts and host tools by `normalize_stream` (`observation.rs:436-452`), each with the full rule of `sanitize` (`observation.rs:485-530`).
    - For a built-in tool's payload, remove the tag characters U+E0000 to U+E007F from every string, with one `characters_removed` notice giving the count. Use the notice the streams already give.
    - Leave every other character as it is. Note that `sanitize`'s range U+E0000 to U+E0FFF also holds the ideographic variation selectors (U+E0100 to U+E01EF), which stay.
    - It is one function beside `sanitize`, applied where the built-in payload is made into an observation, before the bound. Read where that is, and say.
    - A path in `list_dir` or `search_files` that held tag characters reaches the model without them. A later call with it then finds nothing, which is refused as for any path that is not there. Say if you find otherwise.
    - REQ-CTX-008 gains one sentence: text from the task's workspace loses only the tag characters, with the notice; every other character reaches the model as it is in the file. External design §8 (the observation) and `reference/decisions-and-tools.md` (what the model sees) say the same.
    - **Tests:**
      - a file holding a tag sequence, a Persian word with a zero-width non-joiner, a Japanese name with an ideographic variation selector (U+E0100), an emoji with U+FE0F, a byte-order mark, a form feed and a bidirectional control: `read_file` gives the model every character but the tags, and one notice with the tags' count;
      - a file with none of them gives no notice;
      - `replace_in_file` with the text the model read matches the Persian and Japanese lines.

      Name REQ-CTX-008.
12. **A running task under an edited profile** (decision 18; REQ-CAP-010).
    - A task records the policy hash it began under (`crates/mimlys-core/src/task.rs:375`; set at `runtime/control.rs:553`). A running task follows its profile as it is now (`loop_.rs:2774`).
    - When a task resumes and the policy's hash differs from the task's, `run`, `resume` and `status` print one line: for example, `task t-3 began under another configuration; it now follows the configuration as it is, under the profile "workspace"`.
      - `run` and `resume` print it when the task starts again.
      - `status` prints it for each task that is running, paused or halted under a changed policy.
      - Read where the runtime's policy hash is known to each command.
    - Text only: no `--json` field (it would be an addition to a covered document; say where it would go in 0.18).
    - REQ-CAP-010's second sentence becomes: "A running task follows its profile as configured when it resumes, and a changed policy is said; a reduced ceiling applies to running tasks at their next step boundary by revoking the excess, audited." The configuration page says what an edit does to a task already running.
    - **Tests:**
      - a task created, the configuration edited (a tool added to `approval_tools`), the runtime started again: the task resumes under the edited profile (the tool now asks), and the line is printed;
      - with no edit, no line.

      Name REQ-CAP-010.
    - CHANGELOG, under the next release: "Fixed" for 11, "Added" for 12's line.

## Checks

`cargo test --workspace --all-features`; `scripts/check-doc-refs.sh`, `check-doc-rules.sh`, `check-req-tests.sh --strict`, `check-book-blocks.sh`, `check-rfcs.sh`. CI on the head, every platform.

## What to return

`.git-exclude/review-requests/022b-the-runtime-held-to-its-decisions/README.md`:
- each item: done, stopped (with why), or wrong (with what you read);
- for item 3, the segment chosen and the notice's text for each case;
- for item 8, each row's writers and the old store's test;
- the CI run of the head.
