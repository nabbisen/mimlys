# Handoff 018b — `mimlys demo` and `mimlys init` (release 0.15, phase 2)

**Status (2026-12-02): items 1 to 5 landed at `414e774`** (as three commits, `957b7e3`, `08ae1e9`, `414e774`; `.git-exclude/reviewed/handoff-018b/README.md`); **018b-4 landed at `786222e`** (`.git-exclude/reviewed/handoff-018b-4/README.md`); **018b-5 landed at `a9a52e0`** (`.git-exclude/reviewed/handoff-018b-5/README.md`); **018b-6 landed at `3fe8f1d`** (`.git-exclude/reviewed/handoff-018b-6/README.md`); **018b-7 landed at `fac52e8`** (`.git-exclude/reviewed/handoff-018b-7/README.md`); **018b-8 landed at `c5d6f21`** (`.git-exclude/reviewed/handoff-018b-8/README.md`); **018b-9 landed at `0c50bb2`**, **018b-10 at `e6190d8`**, **018b-11 at `a12837b`**, **018b-12 at `fa1b91f`** and **018b-13 at `6018e3f`** (each with its review in `.git-exclude/reviewed/handoff-018b-<n>/README.md`). **018b is done (2026-12-07).**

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

## After review: 018b-4

**Status (2026-12-02): done** (landed at `786222e`). These are the answers to 018b's thirteen questions that change something, and two findings of the review. All are written into the specification first: external design §19.6 (the look, `look`, the kept demos, the sentence before the event lines, `--url` alone), §10.1 (the card's `[r]eject`) and REQ-APR-007. Build on `main` at or after the commit that carries this section.

1. **`init`'s look sends no completion request.**
   - **Today:** `init`'s look calls `OpenAiBackend::probe_within`, which settles the decision transport by `POST {url}/chat/completions` (`openai.rs`, `try_tools`). On Ollama that request loads the model: memory and time the person did not agree to, since they agreed to a look. `follow_up` then calls `backend.probe()` again for the context warning, a second set of completions.
   - **Needed:** the look is the listing (`GET {url}/models`) and the engine's own read-only context reports, within LIM-M4, at that address only. Add the function to `mimlys-model` beside the probe (the probe does not change). A completion is sent only by the fitness probe, after the person agreed to it (question 5, or `--yes`).
   - **The context warning** comes from the look's reading, or, for an engine that reports its context only once the model is loaded, from what the probe leaves; with neither, it is not said (`status` reads it later). (Question 5.)
2. **`init --json` gains `look`:** `not_asked`, `no_answer` or `answered`. `models_listed` is the list when `answered`, else `null`. (Question 6.)
3. **Kept demos are listed.** The `kept` marker is right (question 3). `status --storage` lists kept demos beside the left ones, each with its path and size: text, and `--json` `demos_kept`, left out when empty as `demos_left` is (question 4). Nothing else removes or touches a kept one.
4. **The card's `[r]eject` follows the profile's `on_reject`** (REQ-APR-007; §10.1). This is the review's finding behind premise 2.
   - **Today:** the card's `r` always sends `halt: Some(false)` (`follow.rs`, `Decision::Reject`), so `on_reject = "halt"` never applies at the card, the place most rejections happen. `mimlys reject` without `--halt` already sends `None`.
   - **Needed:** `r` sends `None`, and the card says what it does for this task: `[r]eject (the model proposes again)` under `continue`, `[r]eject (and halt: this profile's on_reject)` under `halt`. `[h]alt` sends `Some(true)`. The plan's card follows the same rule.
   - **The card must know the profile's choice.** If no view the follower has carries it, add it as an additive field (both ends of a connection are one release).
   - **Then the demo's profile says `on_reject = "halt"` again,** and the demo's own turning of a rejection into a halt goes: the ordinary path does it. Its sentence after a rejection stays.
5. **The sentence before the first event line** (question 2c): the lines with a time are mimlys's own record of the task, as `mimlys run` prints it. One sentence, once, before the first such line. The other three sentences of question 2 stay.
6. **A stop signal at the demo's card** (question 11), on Unix: the demo ends, says that the task was stopped, removes its directory (and keeps it with `--keep`), and the person's store is untouched. Report the exit code it gives. It should be the one `run` gives when stopped at a card; say if not.

**Answered with no change:** the shared-code additions (question 1, 12); the other demo sentences (2a, 2b, 2d); `--url` alone is `other` (7, now in §19.6); the template cites the repository until 018d publishes the book (8); the follow-up skipped when the store is held (9, now in §19.6); the CI step that prints the transcripts (10); Windows's untested interactive paths (11, a limit of the runners). Question 13: the stack landed as three linear commits made from each PR's tested tree. Next time, bring a lower branch's fix onto the upper branch by cherry-pick, not merge.

**Tests,** on all three platforms unless said:
- **item 1:** a stand-in engine that counts requests by method and path. The look (the function, and `init` on a terminal answering yes to looking and no to the probe, Unix) sends `GET` only, no `POST`; with `--yes`, the only `POST`s come from the probe, after the file is written;
- **item 2:** `look` for each of its three values;
- **item 3:** `--keep`, then `status --storage`: listed as kept, not as left, in text and `--json`; a killed demo beside it: one of each;
- **item 4:** the card's words under each `on_reject` (a unit test of the card's text); on a terminal (Unix) `r` under `continue` lets the model propose again, `r` under `halt` halts, `h` halts under both; the plan's card the same; the demo's reject on a terminal still ends with nothing written;
- **item 5:** the sentence is in the demo's transcript once, before the first event line;
- **item 6:** as said, on Unix.

**Mutations:**
1. the look settling the transport (calling the probe again);
2. the card's `r` sending `Some(false)`;
3. `look` saying `not_asked` for an engine that did not answer;
4. `status --storage` listing a kept demo as left.

**Book and CHANGELOG:** `docs/src/reference/cli.md` (`init --json`'s `look`, `status --storage`'s kept demos), `docs/src/reference/configuration.md` (`on_reject`'s line says that it is what the card's `r` does), and a `### Changed` bullet for `on_reject` at the card. Nothing about the look in the CHANGELOG: `init` is new in this release.

**Return:** `.git-exclude/review-requests/018b-4-after-review/README.md`, with the demo's and `init`'s transcripts again (the CI step), the mutations, and CI's skips against the new baseline: tests not run through the daemon **28, 28, 21 and 25**; the others as before. Report `m2_deadline_interrupts_the_interpreter_in_process` if it fails again on Windows (it failed once in PR #255's first run and passed after).

## After review: 018b-5

**Status (2026-12-02): done** (landed at `a9a52e0`). Small: one word, one missing test, one race. Build on `main` at or after the commit that carries this section. The specification is amended first (external design §19.6: `stopped`, and which context reads the look makes).

1. **A demo ended by a stop signal says `outcome: "stopped"`,** not `halted` (018b-4's question 1).
   - **Why:** `halted` tells a script that the person chose to halt at the card, and they did not.
   - **Where:** the text's sentence already says the task was stopped, and only the `--json` word changes. The exit code stays 0.
2. **`task show`'s card under `on_reject = "halt"` is untested.**
   - **The review's mutation:** `ReadApp::on_reject_of` (`app/read.rs`) returning the default for every profile. It survived `approval_card`, `first_hour` and `cli`: every test of the halt wording goes through the follower.
   - **Add:** a test of `task show` on a task waiting at the card, under each `on_reject`, in text: `[r]eject (the model proposes again)` and `[r]eject (and halt: this profile's on_reject)`. Run it embedded and served.
3. **The race in `daemon_served.rs`, `req_cli_008_a_task_that_waits_for_the_user_keeps_the_daemon_alive`.**
   - **The race:** the test waits for the first "past its idle time and stays" line, then asserts that its reason is the waiting task. On a slow runner the first such line can give another reason ("a client is connected", one of the test's own clients). This failed once on Windows in PR #258's first run.
   - **The fix:** wait for a "stays" line that names the waiting task (the same 120 s bound), and keep the other assertions. The daemon's rule does not change.

**Answered with no change** (018b-4's questions 2 and 3): Ollama's `POST /api/show` is part of the look (it reads, and now §19.6 names it); a second read-only look for the chosen model is right.

**Mutations:**
1. the stopped demo saying `halted`;
2. `ReadApp::on_reject_of` returning the default (the review's, which must now be killed).

A race is not shown by a mutation: for item 3, say how the new wait was exercised (for example, the test looped locally under the CPU limits) and paste its count.

**Book and CHANGELOG:** `docs/src/reference/cli.md` (the demo's `outcome` words). No CHANGELOG entry: the demo is new in this release.

**Return:** `.git-exclude/review-requests/018b-5-after-review/README.md`, with CI's skips against the baseline (tests not run through the daemon 28, 28, 21 and 25; the others as before).

## After review: 018b-6

**Status (2026-12-04): done** (landed at `3fe8f1d`). One item, from the lead's mutation in the review of 018b-5 (it survived). §10.1 is amended first.

1. **The card for a task whose profile the configuration no longer has.**
   - **Today:** `ReadApp::on_reject_of` and `App::on_reject_of` read such a profile as `continue`, and the card says `[r]eject (the model proposes again)`. That is a promise the runtime does not keep: a rejection of that task, `r` or `h`, is refused (`reject_action` reads `profile_of` before anything else: `invalid_request`, "profile … is not in the policy"), and its next step cannot run (`loop_.rs`, `profile_of`).
   - **Needed:** `on_reject_of` returns "unknown" (an `Option`, or a third value) for a profile the configuration does not have. The card then shows `[r]eject` with no parenthesis, in both `task show` and the follower's card. The plan's card does the same.

**Tests:**
- **`task show`**, embedded and served, on a task waiting at the card whose profile was then removed from the configuration: `[r]eject` with neither parenthesis;
- **the rejection itself** is refused with `invalid_request`, naming the profile (pin what it says today);
- **an approval** of that task: report what happens (it does not read the profile; the step after it does). Say if it leaves the task in a state the person cannot read. That is a question, not a change.

**Mutations:**
1. the unknown profile read as `continue` (today's code);
2. the unknown profile read as `halt` (the lead's).

**No book or CHANGELOG entry** (the wording is new in this release). **Return:** `.git-exclude/review-requests/018b-6-after-review/README.md`.

**Sign-off (added 2026-12-03):** from 018e, landed at `ee6036d`, CI's `dco` job refuses a pull-request commit without its author's `Signed-off-by:`. PR #261's commit `c6d4766` has none. When you rebase it on `main`, sign it off (`git rebase --signoff origin/main`), and force-push your own branch.

## After review: 018b-7

**Status (2026-12-06): done** (landed at `fac52e8`). One PR. §10.1 is amended first: "Every decision that would set such a task running is refused the same way", and "A step that nevertheless cannot read its task's profile halts the task".

**The finding** (018b-6's question 1, confirmed in the code). A task waits at its card, and its profile is then taken out of the configuration.
- **What happens:** `approve` records the approval and sets the task running. Only the next step reads the profile, and fails with `invalid_request`.
  - **Embedded,** the task is left `running` with nothing running it.
  - **Served,** `approve` does not return.
- **Why:** `approve_action` (`mimlys-core/src/runtime/control.rs`) checks `ensure_backend_configured`, but never the profile. `resume_task` does the same. `reject_action` reads the profile before recording, which is why a rejection is refused cleanly.

1. **One check before every decision that sets a task running.**
   - **What it checks:** the backend and the profile are both configured, and it reads them as the step will.
   - **Where it runs:** `approve` of an action or of a plan, `answer`, and `task resume`.
   - **What it does:** it runs before anything is recorded. A missing profile is `invalid_request` with today's words ("profile … is not in the policy"), and the task stays as it was, at its card.
   - **The name:** say what you call it. If any other command sets a task running, name it and give it the same check.
2. **A step that cannot read its task's profile halts the task `policy`,** naming the profile, and answers whoever follows the task. This is the defence behind item 1, for a configuration that changes under a running task (a daemon reloads none today, so say whether it can happen at all). Never leave a task `running` because a step failed before it ran anything.
3. **The served hang.** Find why the served `approve` did not return.
   - **What to look for:** what the daemon's driver does with the step's error, and what the follower waits for. Say it in the request, from the code.
   - **What to fix:** whatever item 2 does not already fix. A follower must always be answered when its task stops moving.

**Question 2 of 018b-6** (a configuration that does not resolve gives `None`): right. The card makes no claim.

**Tests** (embedded and served, each through `run_bounded`):
- **`approve`, `answer`, `task resume` and a plan's `approve`:** for a task whose profile is gone, each is refused with `invalid_request`. The task stays `waiting_user` with its approval or question pending, and `task show` still shows the card. Once the profile is back, `approve` goes through and the task runs.
- **The served `approve` returns** within its test's bound. This is the test that would have hung.
- **Item 2:** through a test seam, or in a core unit test of the step, a step whose profile cannot be read halts the task `policy`, naming the profile.

**Mutations:**
1. the check removed from `approve_action`: the approve test fails, and the served one fails by its bound, not by hanging forever;
2. item 2's halt removed: its test fails.

**Return:** `.git-exclude/review-requests/018b-7-after-review/README.md`, with CI's skips against the baseline. A CHANGELOG entry under `### Fixed`.

## After review: 018b-8

**Status (2026-12-06): done** (landed at `c5d6f21`). One PR, on `main` at or after the commit that carries this section. The external design is amended first:
- §5.2: `profile_not_in_policy` among the rules of a halt `policy`;
- the driver section: "A step that fails answers every follower", and what "stalled" means;
- §19: `daemon stop` lists the stalled tasks.

1. **Every follower is answered** (the lead's point 2). Today the step's failure is taken once, so a second follower already waiting is never answered. Keep the failure for the task until a decision hands it over, and answer every follower with it, waiting or attaching. A follower that attaches later is answered with the kept failure; it does not step the task again.
2. **`daemon stop` names what it could not pause** (the lead's point 3). A stalled task is listed apart from the paused ones: its id, its failure, and that the next start recovers it. Text and `--json` (`stalled: [{task_id, error}]`, absent when empty).
3. **A stalled task is visible.** Through a daemon, `task show` and `task list` say that the task is stalled, with its failure. The store's state stays `running`; nothing is written for it. Say how the client learns it from the daemon.
4. **Two things not explained, to be explained** (the lead's point 5):
   - **Mutation 12 ended in 2.6 s** where the unfixed code hung. Say why, from the code. If a stop can take a stalled task for one to pause in some order and not in another, the test must hold in both.
   - **018b-6's served `approval_card` test passes** although its daemon is not restarted for the edited configuration. A test that passes for a reason other than the one it names must be found out. Say what it really exercises. If it does not reach the served path it names, make it.

**Answered:**
- **Item 3's finding (the served approve returns; the hang was `stop`):** accepted. It closes the question.
- **A revocation is not refused** for a missing profile: accepted. A revocation narrows what a task may do, and is never refused for that. The step then halts the task `policy`.
- **Mutations 6, 13 and 14:** accepted, as the request explains.
- **The rule slips** (one `cd` with an absolute path, cargo without `RUST_TEST_THREADS` twice): noted, and owned in the request. Keep to the rules.

**Tests:**
- item 1: two followers of one task, both waiting when its step fails; both are answered. A third, attaching later, is answered with the kept failure;
- item 2: served, `daemon stop` with one paused and one stalled task lists both, each in its place;
- item 3: `task show` of a stalled task, through a daemon;
- item 4: as the explanation finds.

**Mutations:**
1. the failure taken by the first follower, as today: item 1's test fails;
2. `stop` leaves the stalled task out of its report: item 2's test fails;
3. the failure cleared before the hand-over: item 1's third follower is not answered, and the test fails.

**Return:** `.git-exclude/review-requests/018b-8-after-review/README.md`, with CI's skips against the baseline, and a CHANGELOG line under `### Fixed` for items 1 and 2. Every commit is signed off (`git commit -s`).

## After review: 018b-9

**Status (2026-12-06): done** (landed at `0c50bb2`). Small, one PR, on `main` at or after the commit that carries this section. §19 is amended first: `daemon status` names the stalled tasks.

1. **`daemon status` names the stalled tasks** (the lead's point 3). The daemon's status frame already carries them for `task show` and `task list`, but a person who runs `daemon status` is told nothing. Each stalled task gets a line, with its failure and that the next start recovers it, in the words `daemon stop` uses. In `--json`: `daemon.stalled: [{task_id, error}]`, absent when none.
2. **Read `daemon restart`'s output once** (the lead's point 5). It prints the stalled lines of the stop it makes, then starts. Paste its text and `--json` with one paused task and one stalled. Say whether a reader can tell what was paused and resumed, what was stalled, and what the new daemon's start recovered. If a line misleads, fix its words.

**Answered:**
- **Item 4a:** accepted. The account agrees with the order in `run_step_in_span`, and the stop's two pure selections make it not matter.
- **Item 4b:** accepted. The old test is left as it is, and `daemon_stale_profile.rs` covers a daemon running through the edit.
- **Mutations 3 and 6** (carried by the core, embedded and unit tests, not by a served one): accepted. Neither can be forced on a served daemon without timing.
- **The restore denied while the work was uncommitted:** that is the harness doing its job. Commit before mutating, as you then did.

**Tests:**
- item 1: served, a stalled task in `daemon status`'s text and `--json`, and the field absent when none;
- item 2: the outputs pasted in the request; a test only if a word changes.

**Mutations:**
1. `daemon status` without the stalled lines: item 1's test fails;
2. `stalled` present in `--json` when empty: item 1's test fails.

**Return:** `.git-exclude/review-requests/018b-9-after-review/README.md`, with CI's skips against the baseline, and a CHANGELOG line under `### Changed` for item 1 (or under the 018b-8 entry, if that is where it reads best). Every commit is signed off (`git commit -s`).

## After review: 018b-10

**Status (2026-12-06): done** (landed at `e6190d8`). Small, one PR, on `main` at or after the commit that carries this section. §19 is amended first: `daemon restart` says what its start made of each stalled task.

1. **`daemon restart` says what became of a stalled task** (018b-9's item 2, the finding of the request). Today the stop's line says the task "stays `running`, and the next start recovers it", and nothing after the start says what the start did. A reader who stops at the end may think the task is still stalled.
   - **Text:** after the start's line, and before the resumptions, one line per task the stop found stalled: `task <id>, stalled before the restart, is now <state>`, where `<state>` is the words `task show` uses for the task's state (for example `halted (recovered after a restart; resume to continue)`). Use the existing state words; do not write new ones.
   - **Read, never assume.** The state is read after the start, as `task show` reads it through the daemon. A recovery may leave the task `halted` (`recovered` or `unknown_outcome`), or `running` again under `recovery.auto_resume` (`plan_recovery`). No word in the line may name a state that was not read.
   - **A read that fails** is said on standard error, naming `mimlys task show <id>`, and the restart goes on, as a resumption that fails does today. The entry in `--json` then has no `state`.
   - **`--json`:** `daemon.stalled: [{task_id, error, state, halt_reason?}]`, with `error` the failure the stop reported, and `state` and `halt_reason` the task record's after the start. Absent when the stop found none, as in a stop's report.
   - **Not resumed.** A stalled task is not resumed by the restart; only what the stop paused is. Do not change that.
2. **Read it once with `recovery.auto_resume = true`.** Paste `daemon restart`'s text and `--json` with one stalled task, and say what the line says and what `task show` says just after. If the recovered task runs and stalls again, say so; do not hide it, and do not fix it here.

**Answered:**
- **018b-9's item 2:** accepted. The two gaps were omissions, and leaving a contract change to the review was right. Item 1 above is that change.
- **The lead's point 2** (`daemon status` counts a stalled task as `running`): accepted as it is. The count and `running_tasks` are the store's, as in `task list`, and the stalled line under them says the task stays `running`.
- **The lead's point 3** (`status` says nothing of a stalled task): accepted. `status` names no task in any state: it is the runtime's overview, and `daemon status` and `task list` name the tasks.
- **The lead's point 4** (two refused commands worked round): a command the harness refuses is reported in the request and left, not run again in another form, even when the refusal looks mistaken. The owner decides whether to allow it. Saying so in the request was right. Keep to the rules on `cd` and on one temperature reading per cargo command, too.

**Tests:**
- item 1: served, `daemon restart` with one paused and one stalled task. The text has the stalled task's line after the start's line, with the state `task show --json` gives for the same task just after. `--json` has `stalled` with one entry, its `error` the stop's, and its `state` equal to `task show --json`'s. With nothing stalled, there is no such line, and no `stalled` key.

**Mutations:**
1. the lines after the start left out: item 1's test fails;
2. the state written as `halted` without reading the task: item 1's test fails if the test also runs the `recovery.auto_resume` case. If that case cannot be held without timing, say so and keep the comparison with `task show`;
3. `stalled` present in `--json` when empty: item 1's test fails.

**Return:** `.git-exclude/review-requests/018b-10-after-review/README.md`, with CI's skips against the baseline, and the CHANGELOG line of 018b-9 extended (or a new one under `### Changed`). Every commit is signed off (`git commit -s`).

## After review: 018b-11

**Status (2026-12-07): done** (landed at `a12837b`). One PR, on `main` at or after the commit that carries this section. The specification is amended first: §19 ("A stalled task holds no place", "A daemon drives every task its start's recovery set running", and `daemon restart` reads through the daemon), REQ-SCHED-001 and LIM-X1.

018b-10's item 2 found what neither 018b-8 nor the review saw. The daemon's line counts the tasks the store says are `running` (`Driver::ahead_of`, `ahead_of_new`), and so does `Runtime::resume_task` (LIM-X1, REQ-SCHED-001). A task no step runs is still counted, so the line stops behind it.

1. **A stalled task holds no place** (§19; REQ-SCHED-001).
   - **Today:** a stalled task is `running` in the store. Every task started or resumed after it waits in line behind it until the daemon's next start, and a user who did nothing wrong sees their task never start.
   - **Wanted:** LIM-X1 counts the tasks a step runs. When a task stalls, the next task in line starts. A task created or resumed later is not put behind a stalled task.
   - **The runtime's own check:** `Runtime::resume_task` counts the store too, and the driver knows which tasks are stalled. Choose how the runtime learns it: a set passed in, or a check the driver makes in its place. Say in the request what you chose, and why. Embedded mode has no stalled task and does not change.
   - **The stalled task itself** stays `running` in the store, named stalled, with its failure, as today. The next start recovers it.
2. **A daemon drives every task its start's recovery set running** (§19; `recovery.auto_resume`).
   - **Today:** `App::recovered` is read by no command. A task the recovery set running gets no step, and it holds the place for the daemon's life (the request's run: `steps 0 of 40`, no event for 12 s, the resumed task queued behind it).
   - **Wanted:** at its start, after the recovery, the daemon drives each such task, in the order the recovery found them. Each takes the place or waits in line, as a resumed task does, and its step runs.
   - **A task the recovery set running is never left with no step and no stall.** If its step fails for a fault, it stalls (item 1), and the line goes on.
   - **The line's form for a task already `running` in the store** (only one can take the place) is yours to design within the line as it is. If it needs a change to the store or the wire, ask first, in the request.
3. **`daemon restart` reads the state through the daemon**, as `task show` does: the record, and the daemon's stalled list over it. A task that the start recovered, drove, and that stalled again is said to be stalled, with its failure, never merely `running`.
   - In `--json`, such an entry gets `stalled_again: {error}` beside `state`, absent otherwise. Say whether `task show --json`'s `stalled` key, `{error}`, should be the shape instead, and use it if it fits.
4. **Report only, do not fix:**
   - **(a) Decisions under a daemon.** Only `resume` (and creation) meets LIM-X1. Say, from the code and one run, whether `approve`, `reject` or `answer` on a task waiting for you sets it running while another task runs its step, and whether their steps then run at once. 018b-9's paste showed `tasks: 2 running`, one of them stalled.
   - **(b) `recovery.auto_resume` in embedded mode.** Say, from the code and one run, what drives a task the recovery set running when no daemon serves, and what the user is told of it.

**Answered:**
- **Mutation 10** (the failed read's line on standard output): accepted. Swapping both arms is caught; the content of the failed read is held by the unit test; and no served restart can make its own read fail without a seam made for the test.
- **Item 2's finding:** accepted, and it is items 1 and 2 above. It was the most useful finding of this round.
- **The read from the store rather than through the daemon** (the lead's point 3): it agreed in every case of 018b-10. Item 3 changes it, because item 2 makes a recovered task able to stall again at once.
- **`task show`'s colon, not the handoff's parenthesis:** right. The rule was to use `task show`'s words, and the example was written by hand.
- **The Edit tool after a refused heredoc:** acceptable. The harness refused the form of a shell command ("too complex to verify"), not the change. The Edit tool is the normal way to change a file, and it is checked on its own. What may not be done is to reach, in another form, an action that was refused for what it does. Saying so in the request was right.
- **The thermal slips:** noted. The reading comes immediately before each cargo command, in a call of its own.

**Tests** (each served test of items 1 and 2 is first seen to fail on `main`, within a bound, never by hanging):
- **item 1:**
  - with a stalled task, `mimlys run` of another task runs its step and ends, and is never queued behind the stalled one;
  - the same for `task resume` of a paused task;
  - `daemon status` shows the stalled task as stalled, and the other as running.
- **item 2:**
  - under `recovery.auto_resume`, a task recovered `running` (a daemon killed while its step ran, then a start) runs its next step with no command naming it;
  - with nothing to recover, no task is driven.
- **item 3:** the 018b-10 `auto_resume` case. The line says a state `task show` gives for the task just after it: `running`, or stalled with its failure, never `halted`. If the exact comparison cannot be held without timing, say so and assert what can be held.

**Mutations:**
1. the driver counts a stalled task again: item 1's `run` test fails;
2. `resume_task` counts a stalled task again: item 1's `task resume` test fails;
3. the start drives no recovered task: item 2's test fails;
4. the restart reads the store alone: item 3's test fails, if it can be held.

**Return:** `.git-exclude/review-requests/018b-11-after-review/README.md`, with CI's skips against the baseline, item 4's two reports, and a CHANGELOG line under `### Fixed` for items 1 and 2. Item 2 is a defect of 0.14.0 under `recovery.auto_resume`; say so in the line. Every commit is signed off (`git commit -s`).

## After review: 018b-12

**Status (2026-12-07): done** (landed at `fa1b91f`). One PR, on `main` at or after the commit that carries this section. The specification is amended first:
- §19, four bullets after "A daemon drives every task its start's recovery set running";
- the transition table and §16.3's recovery (`recovery.auto_resume` at a daemon's start only);
- REQ-SCHED-001 and REQ-PERS-007.

This round closes what 018b-11 found. Every item keeps the form 018b-11 built: a task `running` in the store that waits in line, marked as no step running it. No change to the store; a wire change only where item 1 needs one.

1. **A task that waits in line with no step in flight is at its boundary** (the request's question 1).
   - **Today:** a pause leaves such a task in line, `daemon stop` lists it nowhere, and the next start recovers it again.
   - **Wanted:** a pause, the user's or a stop's, pauses it at once (`running` → `paused`, as the loop's boundary does) and takes it out of the line.
   - **`daemon stop`** lists it among the paused tasks, and `daemon restart` resumes it.
   - This covers the tasks of item 2 too.
2. **A decision waits for the place, as a resume does** (item 4a of the request; REQ-SCHED-001).
   - **Today:** `approve`, `reject` and `answer` set a task running beside the one that runs.
   - **Wanted:** the decision is recorded at once, as today. If another task holds the place, the decided task waits in line behind it, in the form of 018b-11's item 2: `running` in the store, marked, an entry the line hands over in its turn. Its step then runs. A `grant` or `revoke` that sets a task running does the same.
   - **The command that follows the task** says that it waits (`queued behind task <id>`), as a resume that waits does. Use the existing words.
   - **`daemon status`** never shows more than LIM-X1 tasks running.
   - When the place is free, nothing changes from today.
3. **What holds no place, everywhere it is counted** (the request's question 2, and one more case).
   - **The probe:** the probe's own runtime counts what LIM-X1 counts. Share the set, or pass it; say which. `model probe` through a daemon is then not refused while a task is stalled. The daemon's pre-check reads `running_tasks()` again.
   - **What the start found `running` and the recovery left as it is** (a newer release's word, `RecoveryPass::left`) is marked too, so that it holds no place. Today it would hold the place for the daemon's life.
4. **`recovery.auto_resume` is a daemon's** (the request's question 3, item 4b).
   - **Wanted:** an embedded command's recovery halts the task `recovered`, as with `auto_resume = false`, and the user resumes it as for any recovered task. Pass the option only to the daemon's recovery.
   - **The `conflict` of LIM-X1** (`resume_task`) names the task that holds the place: `task <id> is running` in place of `1 task(s) already running`. Keep the rest.
   - **The configuration reference** (`configuration.md`, the `auto_resume` line, and the two paragraphs that mention it) says that the option is honoured at a daemon's start only.
   - **CHANGELOG under `### Fixed`:** a defect of 0.14.0 and earlier.
5. **The idle-exit test is racy** (the first CI attempt of 018b-11, `daemon_lifecycle.rs:328`).
   - **Why:** since 018g-4, a daemon that ends holds the store after it stops answering, and `status` says `running: true, answers: false` then. The test asserts `running: false` once, at the moment its socket stops answering.
   - **Wanted:** it waits, within its bound, for `running: false`.

**Answered:**
- **The design of 018b-11:** accepted. The set lives in the runtime, the driver is its only writer, and everything that counts LIM-X1 reads `running_tasks()`, so that one definition of "a task a step runs" serves the line and the runtime alike.
- **Questions 1 to 3:** items 1, 3 and 4.
- **Item 4a:** item 2. Steps did take turns, but the store said three tasks were running where the requirement allows one, and a user reading `daemon status` is told something the specification says cannot happen.
- **`stalled_again: {error}`:** accepted, for the reason given. §19 is not changed for it.
- **The restart's "stalled again" held by order:** accepted. The line is true when read.
- **Mutation 14:** item 3's test kills it.
- **Mutation 15 and the test added for it:** good.
- **The corrected comment in `main.rs`:** good.
- **The re-run of the Rosetta job:** item 5 explains it from the code: a test fault, not this change.
- **The incidents:** acceptable as reported.

**Tests** (served unless said; each served test of items 1 to 4 is first seen to fail on `main`, within a bound):
- **item 1:**
  - a recovered task that waits to be driven, then `task pause`: it is `paused` at once, and out of the line;
  - with one such task, `daemon stop` lists it as paused, and `daemon restart` resumes it.
- **item 2:**
  - A runs a slow step; B, waiting for approval, is approved. B's command says it is queued behind A, and `daemon status` shows 1 running and 1 queued. B's `step.started` comes after A's step ends;
  - the same for `answer`, and for `reject`;
  - with the place free, an approval runs at once.
- **item 3:**
  - a daemon's `model probe` while a task is stalled is not refused;
  - a core test: a task the start found `running` and left as it is holds no place.
- **item 4:**
  - embedded, `auto_resume = true`: a run killed while its step ran. The next command leaves the task `halted` `recovered`, `run` of another task runs, and `task resume` continues the first;
  - a core test of the `conflict`'s words.
- **item 5:** the test, as fixed.

**Mutations:**
1. a pause leaves a waiting task in line, as today: item 1's test fails;
2. a decision hands the task over whatever holds the place: item 2's test fails;
3. the probe's runtime counts the store: item 3's probe test fails;
4. the left-as-is task is not marked: item 3's core test fails;
5. the embedded recovery honours `auto_resume`: item 4's test fails.

**Return:** `.git-exclude/review-requests/018b-12-after-review/README.md`, with CI's skips against the baseline, and CHANGELOG lines under `### Fixed` (items 2 and 4; item 1 may share 018b-11's line). Every commit is signed off (`git commit -s`).

## After review: 018b-13

**Status (2026-12-07): done** (landed at `6018e3f`). Small, one PR, on `main` at or after the commit that carries this section. No change to the specification. This is the last round of 018b; the release candidate (018f) follows.

1. **A task that is not `running` is never marked** as no step running it.
   - **Why:** the architect's mutation of 018b-12 survived the core tests. In `place_decided`, the mark was left on a task that a decision did not set running (a rejection that halts it).
   - **Why it did no harm:** every later path that sets the task running goes through `hand_over`, which clears the mark, and the task's end clears it too.
   - **Wanted:** the state is still never left wrong. Assert, in the core tests of a decision that halts the task and of a refused decision, that the task is not marked afterwards.
   - **Mutation:** the `clear_stepless` in `place_decided`'s `!running` branch removed. The test fails.
2. **Show the idle-exit test's race gone.** Run `req_cli_008_an_idle_daemon_exits_by_itself_and_says_so_in_its_log` 30 times on `main`'s head, under the machine's limit, while the rest of `daemon_lifecycle` runs beside it (`RUST_TEST_THREADS=3`). Report the count. If it fails once, say how, and do not fix it before the review.

**Answered:**
- **Mutation 8** (the `waiting_user` check before marking a decided task): accepted. A task with a step in flight is in what LIM-X1 counts, so `ahead_of` returns none for it, and a refusal clears the mark.
- **Mutation 10** (the grant's `say_if_queued` with no case): accepted, and kept. A grant does not set a task running today. If one ever does, the client then says that it waits, at the cost of one short request. Robustness is worth that.
- **Mutation 11** (the embedded `starting` lock for decisions): accepted. The CLI makes one request per process.
- **The rewritten `start_check` test:** accepted. Item 4 of 018b-12 made the old path impossible by design.
- **Writing the request into the main checkout:** the request's own folder, `.git-exclude/review-requests/`, is where a request belongs, and the lead read it there. Do as the lead's brief says, and say in the request when you also copy it.
- **The temperature polled in a loop:** acceptable, if the cargo command follows a reading of its own. Say so in the request.

**Return:** `.git-exclude/review-requests/018b-13-after-review/README.md`, with CI's skips against the baseline. No CHANGELOG line: nothing changes for a user. Every commit is signed off (`git commit -s`).
