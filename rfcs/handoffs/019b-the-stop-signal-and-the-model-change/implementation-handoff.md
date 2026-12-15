# Handoff 019b — The stop signal says what is true; a model change is told to whoever follows (release 0.16, phase 2)

**Status (2026-12-15):** open.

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
