# Handoff 019b — The stop signal says what is true; a model change is told to whoever follows (release 0.16, phase 2)

**Status (2026-12-19):** landed at `50b72db` (review: `.git-exclude/reviewed/handoff-019b/README.md`); 019b-2 landed at `691831e` (#321; review: `.git-exclude/reviewed/handoff-019b-2/README.md`). 019b is complete.

**RFC.** [RFC 019](../../accepted/019-the-contract-kept.md), decisions 3 and 4. **From.** The scope of 0.16 (`ROADMAP.md`, "Release 0.16"), authorized by the owner on 2026-12-14. 019a is done; 019a-4 (two tests) can go beside this.

**Specification** (amended before this handoff):
- **REQ-CLI-005:** the sentence "From 0.16 (RFC 019 decision 3)…".
- **REQ-MDL-010:** `task.model_changed`, and every follower says the notice.
- **External design §19.2:** the stop-signal paragraph.
  - Its first sentences were spliced together by an earlier edit. They are rewritten, and they now say: the first signal's two lines; every command that sends a request listens while it is in flight; the second signal's `interrupted` document.
- **External design §18:** the kind `interrupted`, with `detail.request`.
- **External design §17.1:** the event `task.model_changed{backend, was, now}`.
- **External design §20:** the model-change row.

**Purpose.**
- **A script cannot tell what a second signal left.**
  - A second signal during a request ends the command at once (`follow.rs:580`, `leave_process`: `std::process::exit(1)`). Under `--json` it writes nothing to standard output.
  - The request may have taken effect, or not. A script gets an exit 1 with no document, and no way to find out which.
  - The request's id is in every event the request wrote (`request_id`, external design §17.1), but the command never knows it: `Client::send` makes it and keeps it (`client.rs:284`).
- **The first signal's line is not always true.**
  - It always says `the task pauses when the step in flight has finished` (`messages.rs:369`, printed at `follow.rs:484`), even when no step is in flight and the pause was taken at once.
  - The runtime's answer says which happened (`Reply::Noted` or `Reply::Task`, `handler.rs:225-232`), but `start_no_new_action` drops it (`follow.rs:121-128`, `.map(|_| ())`).
- **Some commands that send a request do not listen at all.**
  - `task cancel` (which can wait up to LIM-O19), `task pause`, `promote`, `rollback`, `task delete`, and every `--detach` command get the system's default for a signal. The process is killed and nothing is said.
  - `grant` and `revoke` of a running task listen only after their request.
- **A signal just before the request is not said.**
  - A signal that comes before the request is sent is held with no line (`follow.rs:329-349`, `(None, _) => Then::Held`).
  - One more signal during the request then makes the command leave, though the person was never told that the first one counted.
- **Several commands have no signal test.**
  - `task resume`, `reject`, `answer`, `task new`, and the commands above have none in their request.
  - In served mode, nothing tests a second signal during a request.
- **A model change is told only at a start, and only for some commands.**
  - The notice (`main.rs:900-910`) runs for `task resume`, `approve`, `reject` and `answer` before their request. It is a prediction made before any step.
  - A daemon's start of a task from its line, a `grant` or `revoke` that resumes a task, and a follower that joins later never say it.
  - No event records the change (`event.rs`, `Event::name`).
- **Why now:** each of these is part of what 1.0 freezes: the error kinds, the events, and what a script reads after a signal.

## Items

1. **The request's id, known before it is sent.**
   - The command makes the id of the request it is about to send. It gives the id to `Signals::requesting` for the window, and sends the request with it.
   - `Client::send_as` already takes an id. The verbs that call `create_task`, `resume_task` and the like use a form that takes the id, or returns it before the call blocks: the shape is yours.
   - **Do not log the id or the request's content.** The id goes only where item 2 says.
2. **The second signal in a request writes the `interrupted` document.**
   - Before it exits 1, `leave_process` writes, under `--json`, the error document to standard output:
     - `{"error": {"kind": "interrupted", "message": <the leaving line's words>, "detail": {"request": "<id>"}}}`;
     - it flushes, then exits.
   - The standard-error line is as today. A closed standard output does not stop the exit: the rule for a closed pipe holds (004e).
   - **The kind `interrupted`:**
     - it joins the one list of kinds (`ERROR_KINDS`, `runtime.rs:263`, or its successor: one list, not two);
     - its exit code is 1;
     - the runtime and the daemon never make it.
   - **Add a test that pins the complete list of kinds** (none does today): `invalid_request`, `not_found`, `state`, `denied`, `conflict`, `unavailable`, `interrupted`, `internal`.
3. **Every command that sends a request listens while it is in flight.**
   - List every command that sends a request that changes something (the requests of external design §4), and say which listens today.
   - Each one that does not gets the window. Its first line, for a command that follows no task, is:
     - `stop signal: the request is being handled (press Ctrl-C again to leave now)`;
     - its leaving line is `signal_leaving_request`'s.
   - `grant` and `revoke` of a running task listen during their request too.
   - **A command that only reads** (`status`, `task show`, `events`, `task list`, `metrics`) is not in this item. It sends no request that changes anything, and a signal ends it as it does today.
   - `model probe` and the daemon have their own listeners and are not changed. Say so if you find otherwise.
4. **A signal just before the request is said.** If a signal was held when the window opens, its first line is said then, and it is the first signal. The next signal leaves.
5. **The first signal's line says which pause it is.**
   - Use the stop request's answer. `Reply::Noted`, a step holds the task: today's line. `Reply::Task`, the pause was applied: `stop signal: the task pauses now: no step was in flight`.
   - The answer crosses the daemon's wire as it is, so served and embedded say the same.
   - The waiting lines for an action that cannot be undone (`signal_waiting`) are not changed.
6. **`task.model_changed{backend, was, now}`.**
   - **When:** the loop writes it when a step's decision records a model (`loop_.rs:813-825`, `step.model`) that differs from the last model a step of the task recorded, or, when no step did, from the model the task's creation recorded (`task.versions.backend.model`). This is the comparison `Runtime::model_change` makes (`control.rs:1149`).
   - **Not when** either model is unknown (`None`).
   - **In the same transaction** as the write that records that step's model, with its events (REQ-PERS-003). Say which write that is.
   - **The fields:** `backend` is the backend's name; `was` and `now` are the models. The event is listed in `Event::name` and its tests.
7. **The notice, said from the event.**
   - Every command that drives or follows a task, embedded or served, prints `model_changed_notice(backend, was, now)` on standard error when it meets `task.model_changed`. Those are the start notice's words.
   - **Once per command:** a command that said the start notice for the same `was` and `now` does not say it again from the event.
   - The start notice stays. `events` shows the event as an event line, as for any other event, with no notice.
8. **The book and the CHANGELOG.**
   - **The book:** `docs/src/reference/cli.md`'s stop-signal text and its error kinds, and any page that quotes the first signal's line or says a second signal writes nothing.
   - **CHANGELOG (Unreleased):**
     - **Changed for scripts:** a second stop signal under `--json` now writes a document where it wrote nothing; commands that did not listen now do.
     - **Fixed:** the first signal's line; the signal just before a request.
     - **Added:** the kind `interrupted`; the event `task.model_changed`.

## Tests

- **The signal in a request, every command of item 3 and the ones that already listen** (`run`, `task new`, `demo`, `task resume`, `approve`, `reject`, `answer`, `grant`, `revoke`):
  - Each is run with the request held, embedded and served.
  - The seam `MIMLYS_HOLD_IN_REQUEST` (`follow.rs:707`) holds only the request that creates a task, and only in the creating process. Extend it, or add one in its form (debug builds only), so that it holds:
    - the request of every command here, embedded;
    - the daemon's handling of it, served.
  - Say how.
  - **First signal:** the command says its first line and goes on.
  - **Second signal:** it exits 1 within LIM-O1, and under `--json` its standard output is the `interrupted` document with `detail.request`.
  - **The id is the real one.** When the request took effect (served: the daemon goes on; release the hold), `events --json` holds an event whose `request_id` is `detail.request`.
  - A table-driven test is welcome.
  - Name each test for REQ-CLI-005.
- **The signal just before the request:** a signal held, then the window opens. The first line is said, and the next signal leaves.
- **The first signal's line:**
  - a task paused with no step in flight says `pauses now`;
  - a task with a step in flight says today's line;
  - both embedded and served.
- **`task.model_changed`:**
  - a fake backend whose model changes between two steps writes the event once, with the step's write;
  - a step with the same model writes none;
  - a model that is unknown writes none;
  - kill the process at that write's points, before and after: the step's model and the event are together or absent.
- **The notice:**
  - a following command says it once when the start said it;
  - says it once when only the event says it (a `grant` that resumes the task, and a daemon's start from its line);
  - served and embedded.
- **Windows:** the tests that send signals are Unix only today. Say what covers the Windows path (the same `Signals` code behind `ctrl_c` and `ctrl_close`). Do not add a Windows signal harness unless it is small and reliable.

## Mutations

Run each alone, and report what fails:
1. the document written with another id than the request's;
2. one command of item 3 without its window;
3. the first line always today's line;
4. `task.model_changed` written in its own transaction;
5. the follower's notice said again after the start said it.

## Return

- **The review request** at `.git-exclude/review-requests/019b-the-stop-signal-and-the-model-change/README.md`, with:
  - item 3's list of commands, before and after;
  - the write that carries `task.model_changed`;
  - the mutations' results;
  - CI's run with every skip counted against its baseline. The `not served` counts may move, if the new tests are written for the served run: say by how much and why.
- **Open PRs and branches** named, with why each is open.

## After review: 019b-2 (a prune stops at the first signal; a grant says the pause that follows)

**Status (2026-12-19):** landed at `691831e` (#321). **From.** The review of 019b (`.git-exclude/reviewed/handoff-019b/README.md`). 019b landed at `50b72db`. **This must land before 0.16 is released**: item 1 fixes a change that 019b made.

**Specification** (amended before this section):
- **External design §19.2:**
  - the commands that listen are those that send a request of §4 that changes something, `--hold` included; `toolchain grant` and `toolchain revoke` are not among them;
  - the line for `grant` and `revoke` of a running task;
  - `task prune` sends no deletion after the first signal.
- **External design §18:** `interrupted` without `detail.request` for that prune.
- **REQ-CLI-005:** the sentence on `task prune`.
- **RFC 019, Compatibility:** the prune's stop; `record_step_model`.

**Purpose.**
- **`task prune` goes on deleting after the first stop signal.**
  - Before 019b, Ctrl-C ended the prune at once.
  - Since 019b, one listener spans every deletion (`prune.rs:408`), and `execute` (`prune.rs:170`) never looks at it. The first signal says `the request is being handled (press Ctrl-C again to leave now)`, and the prune then deletes every other task it listed.
  - A person who presses Ctrl-C once to stop a deletion loses the tasks they meant to keep, and a deletion cannot be undone.
  - The first line is also said again at each window: `requesting` counts the signals of every earlier window (`held`).
- **`grant` and `revoke` of a running task say less than happens.**
  - Without `--json`, `follows` is false for a running task (`grant.rs:31`, `revoke.rs:24`), so the first signal says the line for a command that follows no task.
  - But the command then follows the task (`finish`), and `bind_step` takes the held signal as the task's own (`follow.rs:385-394`). The task pauses, and nothing said it would.
- **No test sees the follower's notice said from the event.** My mutation ME removed the call in `print_new` (`follow.rs:1241`, `say_model_change(&e.record)`). Every test passed: `mimlys --lib` (407) and `daemon_model_notice` (3). The unit test calls `say_model_change` directly, and the end-to-end test is passed by the start's notice.
- **The CHANGELOG's Fixed entry on listening is not true.** It lists `approve`, `reject`, `answer`, `task resume` and "`grant` of a task that is not running" among the commands that did not listen. They did, except under `--detach`. What did not listen was `grant` and `revoke` of a **running** task.

### Items

1. **`task prune` stops at the first signal.**
   - The deletion in flight finishes. No other deletion is sent after the first signal, whether it came during a deletion or between two.
   - The tasks not reached are `untouched` in the report, as after a deletion that failed (`Outcome::untouched`).
   - The command prints its report. It exits 1 with the error kind `interrupted` and no `detail.request`, beside the report, as a prune that did not finish always does.
   - The text form ends with a message in the shape of `prune_stopped`: it says that a stop signal stopped the prune, how many tasks were deleted, and which were not touched.
   - The first line, said **once** for the whole prune: `stop signal: the deletion in flight finishes and no other task is deleted (press Ctrl-C again to leave now)`.
   - A second signal during a deletion leaves as item 2 of 019b says: the `interrupted` document with that deletion's `detail.request`, and no report.
   - The workspaces that no task refers to are removed before the tasks, and are not requests. Leave them as they are.
2. **`grant` and `revoke` follow a running task, and say so.**
   - Without `--json`, the command follows the task whatever its state, so its first signal is the task's: `follows` is `!out.json()`.
   - For a task that is running, the first line is `stop signal: the request waits for the step in flight; the task then pauses (press Ctrl-C again to leave now)`.
   - For a task that is not running, the line is today's `SIGNAL_REQUEST_BEING_HANDLED`.
   - Under `--json`, nothing changes: the command follows no task, and the line is the alone line.
3. **A test that kills ME.**
   - A follower that meets `task.model_changed` among the events it prints says the notice once, and no start notice said it before.
   - Test it through `print_new`, or through what calls it, not through `say_model_change` alone. A unit test over a reader that holds the event is enough. The way to observe the notice is yours.
4. **The CHANGELOG and the book.**
   - **CHANGELOG:**
     - correct 019b's Fixed entry (see Purpose);
     - **Fixed:** the prune that went on after the first signal. Say that it was never released, or fold it into 019b's entry, since 0.16 is not out;
     - **Changed for scripts:** a stopped prune exits 1 with `interrupted` and its report.
   - **The book** (`docs/src/reference/cli.md`):
     - the `task prune` row and its JSON row;
     - the stop-signal text: the prune's first line, and `grant`/`revoke`'s line for a running task;
     - the list of commands that follow no task: `grant` and `revoke` are in it only with `--json`;
     - the `any error` row: `interrupted` without `detail.request` for the prune.

### Tests

- **The prune:**
  - with three tasks to delete, the first deletion held: the first signal, then release. The first task is deleted, the other two are `untouched`, the exit is 1, the kind is `interrupted` with no `detail.request`, and the first line is said once. Run it embedded and served.
  - A signal between two deletions stops the prune before the next. A unit test over `execute`, or what replaces it, is enough.
- **`grant` of a running task:** the first signal during the request says the new line, and after the request the task pauses. Run it embedded; served too if the seam allows.
- **Item 3's test.**
- The 30-run repetition for each new signal test, as in 019b.

### Mutations

Run each alone, and report what fails:
1. the prune sends the next deletion after the first signal;
2. the prune's first line said at every window;
3. `grant` of a running task with today's alone line;
4. ME: `print_new` does not call `say_model_change`.

### Return

- **The review request** at `.git-exclude/review-requests/019b-2-the-prune-stops-and-the-grant-says/README.md`, with the mutations' results and CI's run with every skip counted against its baseline.
- **Open PRs and branches** named, with why each is open.
