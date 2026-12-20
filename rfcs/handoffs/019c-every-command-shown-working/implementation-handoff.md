# Handoff 019c — One way to mark a block; every command shown working (release 0.16, phase 2)

**Status (2026-12-20):** complete. Items 1 to 8 landed: item 7 at `542b3fc` (#324), item 8 at `1783d8f` (#329), and the stack #323 to #328 with 019c-8's items 1 to 7 at `8f9b8f8`; 019c-9 at `2481af3` (#330).

**RFC.** [RFC 019](../../accepted/019-the-contract-kept.md), decision 5 (1.0 condition 4). **From.** The scope of 0.16 (`ROADMAP.md`, "Release 0.16"), authorized by the owner on 2026-12-14. Phase 1 is done: 019a and 019b have landed.

**Specification** (amended before this handoff):
- **REQ-ENG-009:** every page, one way to mark and one runner, every leaf command run on both families but a command named with its reason.
- **External design §22.3:**
  - the pages are `README.md` and every page `SUMMARY.md` links;
  - the `<!-- tested -->` marker and `tests/book_examples.rs` are retired;
  - `install`'s reason includes the interpreter's download;
  - `console` is not a language;
  - the check reads with a Markdown parser, and the runner reads with the same code;
  - **raw HTML** is refused but a comment on lines of its own;
  - **every command is shown working** (the guard), with `init` the one named exception;
  - the reference page links each command to its example;
  - **the runner's world:** a page's blocks run in one shell, and the world holds the pinned interpreter when the run has it.

**Purpose.**
- **Two mechanisms run the book's blocks, and they contradict each other.**
  - `tests/book_blocks.rs` runs blocks marked `tested`, on the pages for new users only.
  - `tests/book_examples.rs` runs the `sh` block after each `<!-- tested -->` marker, on any page. **All 8 of its blocks on those pages are marked `untested=illustration`**:
    - `how-a-task-runs.md:141, 360, 376, 408, 433`;
    - `reference/storage.md:100`;
    - `running-as-a-daemon.md:36`;
    - `several-tasks.md:87`.
  - Its ninth block, `reference/configuration.md:572`, has no mark.
  - A reader cannot tell from a block whether it is run.
- **Two of its lines do not do what they show.** `task prune --older-than 7d` and `task delete <task>` (`storage.md:103` and `:105`) run with no terminal and without `--yes`, so each exits 0 and deletes nothing (`task.rs:258-265`; `prune.rs:397-410`).
- **13 of the 34 leaf commands have no block anywhere:**
  - `task resume`, `task pause`, `task cancel`;
  - `approve`, `reject`, `answer`;
  - `grant`, `revoke`, `rollback`;
  - `runtime reap`, `interpreters list`, `toolchain list`, `toolchain grant`.
- **3 more appear only in `untested=` blocks:**
  - `init` (model);
  - `interpreters install` (install);
  - `toolchain revoke` (machine, `uninstalling.md:21`).
- **The check is a 709-line awk line reader** (`scripts/check-book-blocks.sh`). The runner has a reader of its own (`book_blocks.rs:133-213`). So three readers decide what a block is.
- **Why now:** 1.0's condition 4 is "every command shown working". The freeze (019e to 019g) comes after the evidence, not before.

## Items

The order below is the order the work builds on. The PRs are yours to cut. A PR per item, or a stack, is welcome.

1. **One reader, with a Markdown parser.**
   - **`pulldown-cmark`**, the parser mdbook renders with, is a **dev-dependency of `crates/mimlys` only**. It is never a dependency of a published crate. Pin it as the workspace pins others. `cargo deny check` must pass.
   - **One module reads the pages** for the check, the runner and the guard (item 4), for example a shared module under `crates/mimlys/tests/`. The runner's own reader (`book_blocks.rs:133-213`) goes.
   - **`scripts/check-book-blocks.sh` stays the command** a maintainer and CI run, now a thin entry to the Rust check. Its last line keeps its form (`ok: N pages, …`), because the fixtures' `pass:` lines and `book_blocks.rs:652-713` compare with it. The awk program goes.
   - **The rules are §22.3's, unchanged.** A refusal the line reader made because it could not read a shape (a fence in a list item, in a quote, indented) stays a rule of how the pages are written.
   - **Where GitHub and mdbook differ, the stricter reading wins.** An example is an unclosed `<!--`, which GitHub reads to the next `-->`. `pulldown-cmark` reads as mdbook does, so the GitHub-only refusals of the `comment-open-*` fixtures remain explicit rules in the check, not something the parser gives.
   - **Raw HTML,** the new rule. The pages hold none, inline or as a block, but a comment that stands on lines of its own at the margin and closes there. An autolink is not HTML. Refused, naming the line.
   - **The pages:** `README.md` and every page `SUMMARY.md` links, in every part. The structure fixture `no-part-for-new-users` loses its reason: give it the expectation of the new rule, or remove it, and say which. Any other fixture whose expectation changes is named in the request, with why. **The rest keep theirs.**
   - **New fixtures:**
     - each refused: `<!-- tested -->`; inline HTML (`<span>`); an HTML block (`<details>`); a comment that opens inside a paragraph; `console` as a language;
     - passing: a comment on lines of its own.
2. **One runner: retire `<!-- tested -->` and `tests/book_examples.rs`.**
   - Each of its 9 blocks becomes `tested`, with the ids made by earlier blocks (item 3), or carries an honest `untested=<reason>`. **Its coverage must not be lost:**
     - `run --plan-first`, `run --detach`;
     - `task show`, `events`, `metrics --task`, `task output` (`--result` too);
     - `task new --from-task … --hold`;
     - `promote --patch`;
     - `model probe`, `status`, `status --storage`;
     - `task prune` (both forms), `task delete`;
     - `task list`, `events --follow`;
     - `daemon start`, `status`, `restart`, `stop`.
   - **A line that shows a deletion deletes.** `task delete` and `task prune` are shown with `--yes` where the page means the deletion, and the page says that without `--yes` they ask first.
   - Its placeholders (`<task>`, `<project>`, `<scratch>`) become real values made on the page. A placeholder that stays (a shape to adapt) is in an `untested=illustration` block, and then nothing runs it.
3. **The runner: one shell per page, and the interpreter's file.**
   - **A page's blocks run in one shell**, in order, as a person types them into one terminal: a variable one block sets is there in the next, and a `cd` too. A failure still names its page, its block and the block's line, with the output so far. The shape is yours: for example, each block a file sourced in turn by one `sh -e`, with a marker printed after each.
   - **On Windows, the same in one PowerShell session.** A native command that fails must fail its block, as it does today. Say how.
   - **Why:** the examples need real ids. With one shell, `task=$(mimlys --json task list | …)` is written once, as a twin pair (`sh` and `powershell`), and every later block uses `$task`. `$task` reads the same in both shells, so those blocks are `both-shells` and written once.
   - **The interpreter's file.** `ci.yml`'s `book-blocks-run` job fetches the pinned interpreter on its three platforms, as the test jobs do (`scripts/fetch-interpreter.sh`, `MIMLYS_QJS_WASM`). The runner copies it into the world of the page that needs it, at the name that page gives it. A run without the file fails that page; it never passes it silently. This is the one file the world holds beyond `mimlys` (§22.3).
4. **The guard: every leaf command shown working.**
   - **Move the argument definitions to the library:** `Cli` and its subcommand enums (`main.rs:28` and below) go to a module that `main.rs` uses, `#[doc(hidden)]`. Today `Cli` is private to the binary, so no test can call `Cli::command()`.
     - **No change of behaviour.** `mimlys --help` and every subcommand's help are byte for byte the same. Show it: a test, or a diff of every help text before and after.
     - Nothing of the library's public documentation changes (RFC 019's option A: the program's contract, the adapter SPI and the Loop API; the rest hidden).
   - **A test walks `Cli::command()`** and collects every leaf command (clap's `help` excepted). For each one it needs a `tested` block that runs it **on both families**: a `both-shells` block, or a `sh` block and a `powershell` block.
   - **What counts as "runs":** a line of the block calls `mimlys` (as a word: also inside `$(…)`, and after `&` in PowerShell) with that command's words, after any global options. Take the global options and whether each takes a value from `Cli::command()` itself, not from a list of your own.
   - **The one exception, named in the test with its reason:** `init`, which needs a model engine. 019d's model job runs its block and takes it off the list.
   - **The reference page:** each command's row in `reference/cli.md` links to the block that teaches it (an anchor on its page). The same test checks that the linked page holds a `tested` block that runs that command.
   - **A failure names the command**, and says what is missing: no block at all, or no block for Windows.
5. **The examples, on the page that teaches each command.** The world has no model, so a page that runs a task writes its own try-out configuration, as `getting-started.md` §6 does: a fake backend and a script. The page says, once and plainly, that the example uses the scripted model so that it runs anywhere, and that with a model the same commands apply.

   | Page | Commands to show working |
   |---|---|
   | `getting-started.md` | `rollback` (after its `promote`: `rollback $task --promotion $promotion --yes`, the promotion's id read as the task's is) |
   | `how-a-task-runs.md` | `run --plan-first` and `approve` of the plan; `approve` and `reject` of an action (the page's configuration has `approval_tools`); `answer` (a script that asks); `task resume`; `task cancel`; `task new --from-task`; `task show`; `events`; `metrics`; `task output` |
   | `several-tasks.md` | `task list`; `status`; `events --follow` (of a task that has ended, so that it returns); `runtime reap` (it says `nothing to reap` in a world with no stale runtime: that is the honest example) |
   | `running-as-a-daemon.md` | `daemon start`, `status`, `restart`, `stop`; `run --detach`; `task pause` (a scripted step slow enough, `delay_ms`, that the task is still running when the pause comes) |
   | `reference/storage.md` | `status --storage`; `task prune` (both forms, the deleting one with `--yes`); `task delete --yes` |
   | `install.md` | `interpreters list`; `interpreters install javascript --from <file>` (item 3's file). The download form stays `untested=install` |
   | `reference/host-tools.md` | `toolchain list`; `toolchain grant` of a folder **of the world**, then `toolchain revoke`. On Linux and macOS they say `nothing to apply`; on Windows they change the ACLs of that folder only, which is the world's own |
   | the page that teaches what a task may do (`what-mimlys-may-do.md` or `how-a-task-runs.md`: say which and why) | `grant` and `revoke` of a task's capability |
   | `reference/configuration.md` | `model probe` against the page's fake backend, replacing its unmarked block; its `console` block becomes `sh` and `text` |
   | `reference/external-tools.md`, `reference/host-tools.md` | their unmarked `sh` blocks: marked, `tested` where they can run, else with their reason |

   - **The output examples** (`text` after a command) are copied from what the tested block prints, with `…` where a run differs (ids, times), as §22.3 says.
   - **Do not bend a command to make it testable.** If a command cannot be shown working without a seam that a person does not have, stop and say so in the request, with the command, what is missing and a proposal. Do not add a seam, an option or a mark of your own.
   - **The time of the run.** Report the `book-blocks-run` job's time on each platform before and after. Its timeout is 60 minutes (`ci.yml:419`). If a page grows slow, say which and why.
6. **The pages that describe the mechanisms:**
   - `docs/src/maintainers/repository-guards.md` (the `book-blocks` rows);
   - `CONTRIBUTING.md`, if it names the marker or the runners;
   - the header comment of the check.

   One CHANGELOG line under "Added" for 0.16: every command of the book has an example that CI runs on Linux, macOS and Windows. Read the CHANGELOG diff from line 1 before you push.

7. **Apart from the book: a pause line for a task that has already ended** (from the review of 019b-2, `.git-exclude/reviewed/handoff-019b-2/README.md`, answer 1). **Measure first; it is not a defect anyone has shown.**
   - A held first signal is taken when the command binds (`Signals::bind_step`, `follow.rs`). It sends `StopAtBoundary`. When the task has ended in the meantime, the runtime refuses, and `pausing_of` maps any refusal to `Pausing::AtBoundary`. So the follower may say `SIGNAL_PAUSING` ("the task pauses when the step in flight has finished") about a task that has completed, before it reports the end.
   - **Write the test first:** `grant` of a running task whose remaining step takes no time (the first version of 019b-2's grant test, which ended `completed` 3 times in 30). Show what standard error says.
   - **If the line is said:** a refusal because the task has ended says no pause line, and the task's own end is what the command reports. Other refusals keep today's behaviour. The test then fails before the fix and passes after.
   - **If it is not said,** report the test as it is and change nothing.
   - It is here, not in its own handoff, so that it does not wait: 0.16 must not ship a line that is untrue.

## Tests

- **The check's own test** (`scripts/test-check-book-blocks.sh`, or its Rust successor) over every fixture, the new ones included, and the CRLF reruns.
- **The guard over the real pages passes.** And a test that it fails: a page set (fixtures or a temporary tree) where one command has no block, and one where a command's only block is `unix-only`. Each fails naming the command.
- **The runner's one shell:** a fixture page whose second block uses a variable the first block set passes. One whose second block fails names block 2.
- **Help unchanged:** item 4's proof.

## Mutations

Run each alone, and report what fails:
1. the check accepts `<!-- tested -->`;
2. the check accepts raw HTML (an inline tag);
3. the guard counts a `unix-only` block as both families;
4. the guard does not look past global options (`mimlys --json task list` counts as no command);
5. the runner runs each block in a new shell again;
6. the only tested block of `task pause` removed from its page.
7. item 7's fix undone, if there is one.

## Return

- **The review request** at `.git-exclude/review-requests/019c-every-command-shown-working/README.md`, with:
  - **a table of every command block of the book before and after:** page, line, mark, and what runs it;
  - the 34 commands with the block that shows each, and `init`'s exception;
  - the fixtures whose expectation changed, with why;
  - what stood between a command and its example, if anything did (item 5);
  - the `book-blocks-run` job's time per platform, before and after;
  - the mutations' results;
  - CI's run with every skip counted against its baseline. The `not served` counts should not move: the book runner is not a served test. If they move, say why.
- **Open PRs and branches** named, with why each is open.

## After review: 019c-8 (the stack's fixes before it lands)

**Status (2026-12-19):** landed (`1783d8f`, `8f9b8f8`); review `.git-exclude/reviewed/handoff-019c-8/README.md`. **From.** The review of 019c items 1 to 6 (`.git-exclude/reviewed/handoff-019c/README.md`). The stack #323, #325, #326, #327 and #328 is sound, and it lands as one fast-forward to its top once these are done and CI is green on every job. Item 7 (#324) is reviewed apart and lands on its own.

**First: rebase the stack onto `f47e80f`** (Wasmtime 50.0.5, which turns the audit green). `Cargo.toml` and `Cargo.lock` conflict, because the `pulldown-cmark` line sits beside the Wasmtime pins: keep the pins at `=50.0.5` and add `pulldown-cmark` and `unicase` alone. The fixes may go into the PR each belongs to, or on top as commits of their own: your choice. Say which.

1. **The `grant` example must add what the task lacks** (`how-a-task-runs.md`, "How an action is checked").
   - Today it grants `tool replace_in_file` to a task of the `workspace` profile, which already has every built-in tool (`Policy::shipped`, `policy.rs:268-285`). The text says that "a `grant` adds a capability to one task" and that the waiting approval "is shown again under the new grants": the example adds nothing, so it teaches what is not so.
   - Make the grant one that widens the task within the ceiling. For example, a task run with `--profile read_only`, granted `tool write_file`; or a network destination, with the ceiling's keys in the page's configuration. Say which, and why.
   - The text then says what changed for the task.
2. **The interpreter's file: say where a person gets it** (`install.md`).
   - Today the page says the file is one "you already have (the book's tests put it in the folder they run in)". That speaks to the tests, not to the reader.
   - Say it in the reader's terms. The file is the pinned module that `interpreters install` downloads, from the address it prints as it downloads. Fetch it on a machine that has the network (or from that address with a browser) and bring it over. `--from` checks it against the same hash. The test world's copy is the runner's business, and the page does not mention it.
   - If the page names the address, a test checks that it is the pin's (`scripts/pinned-interpreter.sh url`), so that the page cannot go stale.
3. **The page runner runs once per platform, in its own job.**
   - `check (windows-latest)` took 51 minutes on #327, and reached its 60-minute limit on #326 and #328 (24 minutes on `main`).
   - **The cause is not only the cold cache.** The `check` job runs `tests/book_blocks.rs`, every page, twice: in the workspace run and in the served run. On Windows that is about 250 s each (#327's run 50424858247, job log). `book-blocks-run` runs it a third time, which is its purpose.
   - Run the test that runs every page (`req_eng_009_the_tested_blocks_of_the_pages_for_new_users_run`) only in `book-blocks-run`. The `check` job keeps the runner's own tests (the fixtures, one shell, the PowerShell script, the world). The shape is yours, for example a `--skip` of that one test name in the `check` job's two runs, with a comment that says why. Do not add a runtime skip that would count in the skip lines.
   - Report `check (windows-latest)`'s time after, with a warm cache.
4. **`task pause`: a window that does not depend on the runner's speed** (`running-as-a-daemon.md`). Today the script has two slow decisions (six seconds each), so a runner that stalls twelve seconds between `run --detach` and `task pause` meets an ended task, and the page fails. Give the script more slow decisions (five, for example). The pause still lands at the first boundary, and `daemon stop` waits at most one decision, so the run is no longer, and the window is thirty seconds. No `--wait` (see the answers).
5. **`scripts/check-skip-tier.sh`:** revert its mode change (100644 to 100755, in `d02d0ed`). Nothing needs it.
6. **Names that still say "for new users":** `req_eng_009_the_tested_blocks_of_the_pages_for_new_users_run` (and any other name or comment that says the pages are those for new users) now runs every page. Rename it, and keep `REQ-ENG-009` in the name.
7. **A test that fails on Windows when a log line comes first** (`tests/error_kinds.rs:167`, `req_cli_010_an_internal_error_ends_once_with_what_to_do_in_text_only`). It failed on `main`'s run 50402903770, on a docs-only commit. Its `interpreters install nolang` met another test's hold of the worker's permissions (Windows), and the command logged `waiting for another runtime's write of the permissions …` at INFO, on standard error, before its error line. The log line is the product's design (logging at `info` on standard error); the test's `starts_with` is what is wrong. Read the error from the line that starts with `error (`, and assert that no other line is an error. Look for the same pattern in the tests that read the first line of standard error on Windows, and fix those too; name them.

**For the lead, in `follow.rs` (item 7's follow-up, not the agent's):**

8. **A task deleted meanwhile says no pause line either.** #324 keeps today's line for `NotFound`, as item 7 said. But the line is as untrue there: a task the command followed and the runtime no longer knows has been deleted, and no pause will come. `NotFound` joins `Ended` (call the value what fits both). Add a case to `req_cli_005_a_refusal_because_the_task_ended_says_no_pause_line`. Every other refusal keeps the line.
   - **And the second signal.** After `Ended`, the stage stays `PAUSE`, so a second signal takes the cancel branch (`Signals::stopped`, the `_` arm) and says `SIGNAL_CANCELLING` (or the anyway line) about a task that has ended or is gone. Once the pause is `Ended`, a later signal says no cancel line either, and sends nothing: the task's end is what the command reports. A unit test shows both signals silent.

## Answers to the questions of the request (019c items 1 to 6)

1. **One script for the page, in page order: accepted** for `how-a-task-runs.md`. It uses an existing key (`serve = "on_demand"`), and the page says so once. Add one plain sentence for a reader who runs only some of the examples: the decisions are taken in order, so the examples are run in order, all of them, from the first block.
2. **A `--wait` for `task pause`: no.** It would be a new flag in the contract just before the freeze, for a test. Item 4 widens the window instead, at no cost.
3. **The `grant` example:** item 1.
4. **The Windows timeout:** item 3. Do not raise the limit: the job should return near its old time once the page runner runs only where it belongs.
5. **Parser options:** keep them. Record in the module's comment which options mdbook enables (from mdbook's source, at the version CI installs), and that the two lists match. If they do not, use mdbook's.
6. **The lead's question on superseded runs:** cancelling a run of a commit that is no longer a PR's head is allowed to the lead and the agent from now on: `gh run cancel <id>`, only for runs of commits that no branch has as its head. Say which in the request.

## Return

- **The review request** at `.git-exclude/review-requests/019c-8-the-stacks-fixes/README.md`: each item with what changed, the stack's heads after the rebase, CI on the top of the stack (every job, every skip line against its baseline), and `check (windows-latest)`'s time.
- **Open PRs and branches** named, with why each is open.

## After review: 019c-9 (four small points after the stack landed)

**Status (2026-12-20):** landed at `2481af3` (#330; review `.git-exclude/reviewed/handoff-019c-9/README.md`). **From.** The review of 019c-8 (`.git-exclude/reviewed/handoff-019c-8/README.md`). The 019c stack and 019c-8 have landed. None of these is a defect in what the product does: (a) is a sentence that teaches a wrong reason, and (b), (c) and (d) make a guard say what its name says. For the agent; one PR, on `main`.

(a) **The reason `revoke` voids the waiting request** (`how-a-task-runs.md`, "How an action is checked", the second task). The page says the waiting approval "was for one action under the grants in force when it was asked, so it is void". That reason covers any change of the grants, but a revoke of a grant the action did **not** use asks the request again (external design §16.2: "a request asked again because the grant set changed (a grant, or a revoke of a grant the action did not use)"), and only a revoke of a grant the action **used** withdraws it (`grant_revoked`). Say the true reason: the write needed the grant that was taken away, so its request is withdrawn, and the task goes on without the write. Do not add a block for the other case.

(b) **The page runner only in `book-blocks-run`, held by a rule** (`ci.yml`, `book_blocks.rs`). The jobs `rosetta` and `msrv` also run `cargo test --workspace` and so the page runner. Give them the same `--skip` (each with the comment's reason, or one comment that the others name). Then widen `req_eng_009_the_page_runner_runs_in_its_own_job_only`: **every** `cargo test` line of `ci.yml` outside `book-blocks-run` carries the skip, and `book-blocks-run`'s carries none, so that a job added later cannot run the pages without the test saying so. Mutation: the skip taken out of the `msrv` job.

(c) **`daemon_served.rs:832`** (`req_sec_016_a_request_from_the_daemons_own_tree_is_refused_and_recorded`) runs on Windows and reads the error from the start of the stream (`said.starts_with("error (denied): ")`). Read it through `common::error_line`, or, if a log line cannot come before it, say why in one comment there, as for the reads left in item 7.

(d) **The mdbook version the reader's options were checked against** (`tests/book/mod.rs`, the comment of 019c-8's answer 5). Add a test that the mdbook version `.github/workflows/book.yml` installs is the version the comment names, so that a bump of mdbook fails until its options are checked again and both are moved together. Read the version from the workflow's text, as the workflow test reads `ci.yml`. Mutation: the workflow's version changed.

**Return.** `.git-exclude/review-requests/019c-9-four-small-points/README.md`: the diff, the three mutations and their output, and the skip lines of the four `check` jobs against the baselines. Name the times of `rosetta` and `msrv` before and after.
