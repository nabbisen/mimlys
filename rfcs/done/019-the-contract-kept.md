# RFC 019 — The contract kept

**Status.** Implemented in 0.16.0 (milestone M11: decisions 1 to 10 are delivered by handoffs 019a to 019g, with 019h for Amendment 1, on Linux, macOS and Windows, and the contract is frozen at 0.16.0). Accepted 2026-12-14, by the owner (the scope of 0.16, `.git-exclude/reviewed/scope-0.16/README.md`, "authorized with the recommendations"; decision 8 was option A of its §6). Amendment 1 (2026-12-19) adds decision 10. Amendment 2 (2026-12-23) replaces decision 8 with option B, after the cost of A was measured. Amendment 3 (2026-12-23) says what decision 9's refresh takes, once measured.
**Touches.** `mimlys-persist` and `mimlys-core` (one write per transition, a creation whole or absent, `task.model_changed`); `mimlys` (the stop signal's document and lines, the removals, `conflict`'s `with`); the book and its block check; CI (a real model on three platforms); requirements REQ-PERS-003 and §25; external design §16, §17, §18, §19, §22 and a new contract inventory; the six crates' public items.
**Release.** 0.16.0, the release that prepares 1.0 (milestone M11). 1.0.0 follows it with no change to the contract.

## Summary

**The goal.** 1.0's conditions 1, 3 and 4 met, and the contract frozen, after everything that can still find a defect in it has run.

**The order.**
1. Fix what is untrue or half-made today.
2. Run the evidence: an example for every command, and a real model on three platforms.
3. Write the contract and its policy, make the removals, refresh the dependencies, and freeze.

A freeze before the evidence would carry the evidence's findings into 1.0, where each costs a major version. The walk of 0.15 found six entries in one pass.

## Motivation

The scope's review of 0.15.0 (`076d3e2`) found:

- **A transition written as two transactions.**
  - The step's end commits the task's new state with `step.finished`, then writes `task.state_changed` in a second transaction (`loop_.rs:2562`). The approval request, the approval decision and the revoke do the same.
  - A crash between the two leaves a state that no event records. REQ-PERS-003 itself asked for "its own transaction" per transition and per event.
  - The plan-first paths already commit a transition with its events.
- **A task that can exist without its base snapshot.** Creation commits the task's row before its base snapshot. A creation killed in between leaves a `created` task that fails later, at `promote`, with "not found: base snapshot". No recovery or integrity rule finds it.
- **A stop signal that leaves `--json` empty, and a line that is untrue.**
  - A second signal during a request ends the process with exit 1 and no document on standard output.
  - The first signal says "the step in flight" when none is.
  - No test stops `approve`, `reject`, `answer`, `task resume`, `grant` or `revoke` inside their own request.
- **A model change told only to the command that starts a task.** A task the daemon resumes by itself changes model silently.
- **Two mechanisms that run the book's blocks, and that contradict each other.**
  - One runs blocks that the page labels `untested=illustration`.
  - 7 of 34 commands have a tested example. The reference page has none.
- **CI has no model job.** Condition 1's 7B run is done (M4 report §7), but CI runs no small pinned model.
- **No list of the contract, and no policy for after 1.0.**
  - §22 omits versioned parts.
  - Nothing says what semantic versioning covers. At 1.0, Cargo binds every public item of the six crates.
  - The internal pins are caret, so Cargo may pair a `mimlys` with a newer sibling it was not tested with.
- **Texts that are untrue in 0.15.0:** "`config_version = 1` is read through 0.14" (0.15.0 still reads it), and LIM-E2 and E3 marked provisional in code after they were fixed.

## Decision

1. **One transition, one write (REQ-PERS-003, amended; external design §16.2).**
   - A transition of a task, step, action, approval, question or grant is committed in one transaction with the events that record it. No state is durable without its event, and no event without its state.
   - The persistence calls take the events with the transition, as `record_plan_step` already does.
2. **A creation is whole or absent (REQ-PERS-003, amended; external design §16.2).**
   - A task exists with the snapshot it starts from (its base, or for a fork the snapshot it was forked from), or it does not exist.
   - **One transaction:** the task's row, its grants, `task.created`, `workspace.materialized`, `tool.pinned`, the workspace's state and the starting snapshot's row. The snapshot's files are written and synced before it (REQ-PERS-009), as a fork's already are.
   - **A creation that never committed leaves only what a refused creation leaves today:**
     - a workspace copy that no task claims, which `task prune` lists as `no task: left by a refused creation` and removes;
     - snapshot files that the snapshot journal undoes at recovery.
   - Nothing new is deleted without the user's command (REQ-PERS-010).
   - **A task that an older release left without its starting snapshot** is told plainly by every command that needs that snapshot: its creation was interrupted, and the way out is `task cancel`, then `task delete`. It is never "not found: base snapshot".
   - **Not repaired:** a base snapshot taken after a crash could capture a half-materialized workspace.
   - **Not a new state:** `created → failed` would change the state machine just before the freeze.
3. **The stop signal says what is true (REQ-CLI-005; external design §18, §19.2).**
   - **A second signal that ends a command during its request** writes, under `--json`, an error document before it exits 1. The kind is `interrupted`, new, and `detail.request` holds the request's id, which the store already records (014b). The person, or a script, can then learn whether the request took effect. The document carries the id only, never the request's content.
   - **The first signal's line** says the task pauses now when no step is in flight. Today's line ("when the step in flight has finished") is kept for when one is.
   - **Every command that sends a request** is tested with the first and the second signal inside that request, embedded and served.
4. **A model change is told to whoever follows (external design §17, §20).** An event `task.model_changed` (backend, the model before, the model now) is written with the first step decided by another model. Every follower prints the notice from it, and the start-of-command notice uses the same words.
5. **The book: one way to mark a block, every command shown working (REQ-ENG-009, REQ-CLI-007; external design §22.3).**
   - **The marks of §22.3 apply to every page.** The `<!-- tested -->` runner is retired. Each of its blocks becomes `tested`, with the ids made by earlier blocks, or carries an honest `untested=<reason>`.
   - **A Markdown parser,** a dev-dependency only, replaces the line reader. The fixtures stay.
   - **A test walks the command tree** of the binary's argument parser, and fails for any leaf command with no `tested` block.
   - **Every leaf command gets an example on the page that teaches it,** with the fake backend where a model is needed. The reference page links each command to its example.
   - **The blocks that need a real model** (`init`, `model probe`, the first task) are run by decision 6's job.
6. **A real model on CI, three platforms (1.0 condition 1).**
   - One job per platform runs the M4 task end to end with native tool calls, through llama.cpp and through Ollama. Each engine and a small model are pinned by SHA-256. A download runs only after its hash matches, and the job holds no secret.
   - "End to end" means: a terminal state or the user's wait, with no runtime error. The repair itself is the 7B run's evidence (M4 report §7).
   - The same job runs the book's blocks that need a model. The owner's decision of 2026-11-18 covers the downloads.
7. **The contract written down, its gaps closed, the removals (1.0 condition 3; external design §22).**
   - **A page,** `docs/src/maintainers/contract.md`, lists each part of the contract, where it is defined, and its version. This includes the daemon's frame and hello, the store's record version, and the registry's entry versions.
   - **`conflict`'s `detail.with`:** the holder task's id when this runtime can tell it, absent when it cannot (§5.4, §19.5).
   - **Free-text fields that carry a vocabulary word** are documented as that vocabulary, with the same strings.
   - **Stale marks of "provisional" are corrected.**
   - **Removed:**
     - `config_version = 1`: its refusal names the two edits that convert a file;
     - `status --json`'s `backend`, announced in 0.13.0.
8. **The compatibility policy (REQ-MAIN-001, amended), with option A of the scope's §6.** *Replaced by Amendment 2 (option B): no Rust item is covered at 1.0. The rest of this decision stands, except the cargo-semver-checks job.*
   - **Covered by semantic versioning from 1.0:**
     - the program's contract (decision 7's page);
     - the two Rust tiers that external design §3 declares (REQ-ARCH-004): the adapter SPI (`ModelBackend`, `ToolProvider`, `Executor`, `Persistence`, `WorkspaceProvider`) and the Loop API (`run_step`, `run_until_wait`).
   - **Every other public item** of the six crates becomes `#[doc(hidden)]`, under a crate-level statement that it is not covered. A semver check (cargo-semver-checks) in CI guards the two tiers from 1.0.0 on.
   - **Minor:** a new command, flag, `--json` field, error kind, `detail` key, event, or a value that readers may ignore (REQ-MAIN-006). A raise of the MSRV is minor too.
   - **Not covered:** a message's wording (its kind and keys are covered), and a limit's default within its range.
   - **A configuration or store version** stays readable for at least one minor release after its successor.
   - **The internal pins are exact (`=`).**
   - The CHANGELOG's header points to the policy.
9. **The refresh, the walk, the freeze.**
   - The dependencies are refreshed just before the freeze, and `deny.toml`'s one ignore is re-checked. Amendment 3 says what the refresh takes.
   - Before the candidate, the decisions here are re-read one by one against what was delivered, and so are the book's pages.
   - The architect walks the candidate as for 0.15: Linux in full with a real model.
   - 0.16.0 ships with the contract declared frozen. 1.0.0 follows with no change to it. A defect found in between is fixed in 0.16.x. A fix that must change the contract is announced there, and 1.0.0 waits for it.

**Cut point.** If decision 6 runs long on one platform, 0.16.0 ships without that platform's model job, and condition 1 stays open. 1.0.0 waits for it; nothing else moves.

## Amendment 1 (2026-12-19, a decision names what it answers)

**From.** A partner's letter of 2026-12-19, an IDE that runs mimlys and reads its `--json`, confirmed against the code at `986ac42`. The owner sent the reply, which commits this to 0.16 (review `.git-exclude/reviewed/letter-tekstide-2026-12-19/README.md`).

**The defect.** `approve_action` and `reject_action` name only the task, and decide whatever is pending when they arrive. The CLI's prompt shows a card, waits for the key, and sends the decision for the task (`follow.rs`). A grant from another terminal meanwhile asks the request again under a new `approval_id` (external design §16.2), and the key then answers a request its person never saw, under a grant set they never saw. A plan rejected elsewhere does the same to the plan gate. It breaks the promise of REQ-APR-004: an approval is for one action under one grant set.

**Decision 10. A decision names what it answers (REQ-APR-007, amended; external design §5, §10.4).**
- `approve_action` and `reject_action` take an optional `approval_id` or `plan_version`. A decision that names what is no longer pending is refused with `state`, decides nothing, and its detail names what waits now.
- The CLI's prompt always names the card or the plan it showed. On that refusal it shows the new one, saying that the request was asked again.
- `approve` and `reject` take `--approval <id>` and `--plan <version>`. Without them they keep their meaning.
- **Not taken:** an `Interaction` that sends cards to another application and takes its decisions back. A decision reaches mimlys only from its own user's run of `mimlys`; a client answers through these commands.

## Amendment 2 (2026-12-23, the Rust items: option B)

**From.** The cost of option A, measured before its handoff on `main` at `ad6f1bc` (`.git-exclude/reviewed/decision-8-measured/README.md`). The owner chose B on 2026-12-23 ("Accepted as recommended").

**What was measured.**
- **A covers about 150 of `mimlys-core`'s 295 types.**
  - A trait is covered with every type its methods name, in turn.
  - `Persistence` and `WorkspaceProvider` reach the whole domain model: tasks, steps, actions, approvals, snapshots, events and the policy.
  - The scope had given the cost as an audit and one CI job.
- **`Persistence` changed in every release from 0.12 to 0.16.**
  - Under A, a new method would need a default body. A store's only possible default is a refusal at run time, which would be a store that compiles and then fails.
  - The alternative under A is a 2.0 each time.
- **The Loop API alone embeds nothing.**
  - `run_step` and `run_until_wait` run a task that already exists. Creating, approving and answering one go through `Runtime::handle`, which A did not name.
  - Covering only `ModelBackend` and `ToolProvider` holds together no better: nothing covered could run them.
- **No crate depends on any of the six, apart from mimlys's own** (crates.io's reverse dependencies, 2026-12-23).
- **Two names of REQ-ARCH-004 were never built.**
  - There is no `Executor` or `ApprovalChannel` trait.
  - Execution is `ToolProvider::execute`, and the prompt is the `mimlys` crate's `Interaction`.

**Decision 8, as amended (option B).**
- **The program's contract is covered** (decision 7's page). **No Rust item of the six crates is covered.**
  - Every public item is `#[doc(hidden)]`.
  - Each crate says, in its top-level documentation and its crates.io description, that it is part of the mimlys program and not a library, and that its items may change in any release.
- **The six crates carry the program's version** and depend on each other at exactly that version (`=`).
- **The three tiers of REQ-ARCH-004 remain the architecture's boundaries,** tested as before, with the trait names as built.
- **A later minor release may cover a tier** once someone asks for it and its shape has settled: un-hiding is an addition. cargo-semver-checks comes with the first covered tier, and is not added now, since it would have nothing to check.
- **The rest of decision 8 is unchanged:**
  - what is minor;
  - what is not covered;
  - a configuration or store version readable for at least one minor release after its successor;
  - the CHANGELOG's pointer to the policy.
- **The policy is external design §22.6.**

**Why B (the owner's philosophy).**
- **Clean:** a promise is made only where its shape has settled.
- **Robust:** no store compiles and then refuses at run time.
- **No confusion:** the crates say what they are, where their many public items looked like an API that nobody keeps.
- **It costs nobody anything:** nobody depends on the crates.
- **It can be widened in a minor release,** where withdrawing a promise needs a major one.

**A guard keeps the hiding whole:** a check in the `rules` job refuses a public item at a crate's root that is not hidden, and a crate without the statement.

## Amendment 3 (2026-12-23, the refresh measured)

**Measured at `53ee42f`** (the architect's record, `.git-exclude/reviewed/scope-019g/README.md`):
- `cargo update` moves 106 locked packages within their ranges.
- **Wasmtime 50 left security support on 2026-12-21,** when 52.0.0 was released.
  - A line that is not long-term support is patched for about two months: 49's last patch came the day before 51.0.0.
  - 48 is a long-term-support line, supported for 24 months from 2026-08-20. It was patched with 50 on 2026-12-17 (48.0.12 and 50.0.5).
  - `mimlys-exec` type-checks against 48.0.12, and against 52.0.1, with no change. 48 needs Rust 1.95 and 52 needs 1.98; mimlys's floor is 1.97.
  - mimlys keeps no compiled module on disk, so a change of engine leaves nothing stale.
- **rmcp 3.12 and later make chrono optional,** behind its default feature `chrono`, and mimlys turns default features off. With `=3.17.0`, chrono leaves the graph, and `mimlys-mcp` type-checks with no change.
- **Nine other dependencies have a newer major:** base64, cap-std, generic-array, reqwest, rusqlite, similar, toml and windows-sys, beside the two exact pins. reqwest's 0.12 line has had no release since 2025-12-22.

**Decided** (the architect, under REQ-ARCH-007, amended):
1. **The engine is pinned on Wasmtime's long-term-support line: 48.0.x from 0.16.**
   - **Why:** a release of mimlys keeps a supported engine through all its patch releases, without a major move of the sandbox's engine every two months. A security patch of the line is taken as today, in a patch release.
   - **Then:** the pin moves to the next long-term-support line (60, due 2027-08) within that line's first year, before 48's support ends (2028-08).
   - `status` shows the engine 48.0.x where 0.15 showed 50.0.x. The changelog says why, so that the lower number does not read as a regression.
2. **rmcp moves to 3.17.0,** or the newest 3.x at the refresh. `deny.toml`'s one ignore and the threat register's chrono residual are removed.
3. **The other newer majors are not taken in 0.16.**
   - **Why:** under Amendment 2 no Rust item is covered, so a dependency's major version is not part of the contract. It can move in any later release, and a change a user can see is announced as the policy says. Taking them just before the freeze would add risk to it and protect nothing.
   - The handoff records, for each, why it stays and whether its line still receives fixes.
   - reqwest's move to 0.13 is the first maintenance after 1.0.0 (ROADMAP).

## Compatibility

- **Removed (announced):**
  - `config_version = 1`, refused with the conversion named;
  - `status --json`'s `backend`.
- **Changed for Rust programs** (Amendment 2): every public item of the six crates is hidden and is not covered, and the crates depend on each other at exactly their own version. No crate outside mimlys depends on them.
- **Changed by the refresh** (Amendment 3): the engine is Wasmtime 48.0.x, its long-term-support line, where 0.15 had 50.0.x; `status` reports it. chrono leaves the dependency graph.
- **Changed for scripts:** a second stop signal under `--json` now writes a document (kind `interrupted`) where it wrote nothing.
  - From the review of 019b: `task prune` sends no deletion after the first stop signal, and ends with exit 1, its report (the tasks not reached `untouched`) and the kind `interrupted` with no `detail.request`, where the signal ended the process at once. A new SPI write, `Persistence::record_step_model`, carries `task.model_changed` with the step's model (one crash point, `step_model`).
- **Additive:**
  - the kind `interrupted`;
  - the event `task.model_changed`;
  - from 019a-3: the event `question.withdrawn`, the question's status `withdrawn`, the approval's reason `task_cancelled`, and `task show`'s line for a task an older release left waiting for a decision already made;
  - `conflict`'s `with`;
  - the line that tells a task an older release left without its starting snapshot;
  - from Amendment 1: the request fields `approval_id` and `plan_version`, the flags `--approval` and `--plan` of `approve` and `reject`, the `state` detail keys `approval_id` and `plan_version`, and the prompt's line for a request asked again.
- **Unchanged, unless a handoff finds otherwise and says so:**
  - the store's schema (4);
  - `config_version` 2;
  - the daemon's frame (1) and hello (1);
  - the decision schema (1).
- The event schema (2) gains two events (`task.model_changed`; `question.withdrawn`, from 019a-3), which are additive by §22.

## Phases

| Handoff | What |
|---|---|
| 019a | Decisions 1 and 2: one transition, one write; a creation whole or absent |
| 019b | Decisions 3 and 4: the stop signal's document and lines, its tests in every request; `task.model_changed` |
| 019c | Decision 5: the book's blocks, the parser, the guard, every command's example |
| 019h | Decision 10 (Amendment 1): a decision names what it answers |
| 019d | Decision 6: the model jobs |
| 019e | Decision 7: the contract's page, its gaps, the removals |
| 019f | Decision 8 (as amended by Amendment 2): the policy, the hidden items and their guard, the exact pins |
| 019g | Decision 9 (with Amendment 3): the refresh, the candidate, the walk, release 0.16.0 |

## Not in this RFC

- **Escalation to a remote backend.** RFC 015 has none in part one; its "local-only until 1.0" asks nothing of 1.0.
- **The automatic effort level, and parallel `deep` attempts** (a later RFC).
- **Windows on aarch64,** and everything else of "Not in v1".
