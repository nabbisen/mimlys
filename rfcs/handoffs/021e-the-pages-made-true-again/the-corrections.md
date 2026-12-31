# Handoff 021e: the corrections

How this list was made:

- The whole book and the files around it were read against tag `0.17.1`. For documentation and code, the tag holds the same content as `origin/main`.
- Each finding was checked again for this list:
  - the page line was re-read at 0.17.1 (`git show 0.17.1:<path>`);
  - for every item that says a page is wrong, or that two pages disagree, the deciding code was re-read at 0.17.1.
- Where a correction makes a page follow the code, the decision was read first: the requirement, the RFC or the handoff. When the decision says otherwise, the code may be the defect, so the item is not here.
- Findings that several readers made are merged into one item.

Only text is changed:

- what may change: the pages of the book, the root files, comments in the workflows, the `.github` templates, code comments, the help texts in `cli.rs` and the text of the template `init` writes;
- what does not change: RFCs, handoffs and the released entries of the CHANGELOG.

How to read an item:

- Line numbers are at 0.17.1. They move as you edit, so find each place by its quote.
- Code paths are at 0.17.1.
- "confirmed" means the code was re-read and the item holds. "as reported" means it was not re-read here, and the item says why.
- Items are numbered once across the whole file.
- Some items touch text that another item rewrites; each says "written elsewhere", and the end of this file says where.

Files come in book order: README.md first, then the pages for users, the reference, the maintainers' pages, and then the other files.

## README.md

- **[1] `--yes` with a terminal still asks about the model**
  - Line: 45
  - Says: "(`--yes` answers the questions for you: look at the engine, install the interpreter, measure the model. …)"
  - True: with a terminal, `--yes` answers the look, the interpreter and the probe. `init` still asks you to confirm the one model the engine lists, or to pick one among several (`crates/mimlys/src/commands/init.rs:498-520`). That is the decision: "One alone is confirmed" (external design §19.6).
  - Correction: say that with a terminal, `init` still asks you to confirm the model it found, or to choose one, even with `--yes`.
  - Status: confirmed

## docs/src/getting-started.md

- **[2] `init` looks at one address, and `--yes` still asks about the model**
  - Line: 122
  - Says: "offers to look for it on this machine (its two usual ports only, …)" and "`--yes` answers the rest (look at the engine, install the interpreter, measure the model)"
  - True:
    - The look is made at one address: the chosen engine's usual one (port 8080 for llama-server, 11434 for Ollama), or `--url` (`crates/mimlys/src/commands/init.rs:483-499`).
    - With a terminal, `init` still asks you to confirm the one model listed, or to pick one among several, even with `--yes` (`init.rs:505-520`; external design §19.6).
  - Correction:
    - Say it looks at the engine's usual address on this machine only (8080 for llama-server, 11434 for Ollama), or at `--url`.
    - Say that with a terminal it still asks you to confirm the model, even with `--yes`.
  - Status: confirmed

- **[3] "To be asked before each write" names two of the five tools that write**
  - Line: 143
  - Says: "To be asked before each write, name the tools in your profile's `approval_tools` (for example `["write_file", "replace_in_file"]` …)"
  - True:
    - The default `workspace` profile grants all eight built-in tools (`crates/mimlys-core/src/policy.rs:258-288`).
    - Five of them change the workspace: `write_file`, `replace_in_file`, `delete_path`, and `run_script` and `run_wasm`. The last two write because their `mode` defaults to `read_write` (`crates/mimlys-exec/src/tools.rs:20-29`, `:98-112`).
  - Correction: name all five as the tools that write: `["write_file", "replace_in_file", "delete_path", "run_script", "run_wasm"]`.
  - Status: confirmed

- **[4] Storage does not list the Windows sandbox profile**
  - Line: 288
  - Says: "[Storage] has the table of what lives where: the data directory, your configuration file, the registry of running runtimes and, on Windows, the sandbox's profile."
  - True: `docs/src/reference/storage.md` names no AppContainer profile. Its only Windows row is `toolchain-acls.json`. The profile's place is given on Uninstalling (`docs/src/uninstalling.md:82`).
  - Correction: drop "and, on Windows, the sandbox's profile", and say that Uninstalling names the Windows sandbox profile. (The profiles that the demo and try-out directories leave behind are written elsewhere.)
  - Status: confirmed

## docs/src/install.md

- **[5] Without the worker, a task that calls a worker tool halts**
  - Line: 3
  - Says: "without the worker those three cannot run, and `status` says why."
  - True: if the model calls `run_script`, `run_wasm` or a host tool while the worker is missing, the task halts `tool_unavailable` (`crates/mimlys/tests/worker_missing.rs:127-131`; external design §7.5, `unavailable` halts with `tool_unavailable`).
  - Correction: add "a task whose model calls one of them then halts (`tool_unavailable`); put the worker beside `mimlys` and resume the task."
  - Status: confirmed

- **[6] The attestation check is described as stronger than the command shown**
  - Line: 45 and 63 (the commands), 68 (the claim)
  - Says: "confirms that GitHub recorded this very file, by its digest, as built from this repository's release workflow at the commit of the release's signed tag"
  - True:
    - The commands pass only `--repo nabbisen/mimlys`. That checks the repository. It does not check which workflow signed, or at which ref.
    - Today only the release workflow attests, and only on tags (`.github/workflows/release.yml:476-480`). So the claim holds in practice, but the command does not enforce it.
  - Correction: do one of these:
    - add `--signer-workflow nabbisen/mimlys/.github/workflows/release.yml --source-ref "refs/tags/$version"` to both commands, after you run them against the published 0.17.1 archive;
    - or make line 68 say what `--repo` checks, and which lines of the printed result (the workflow and the ref) the reader must look at.
  - Status: as reported (how `gh` behaves is taken from its documentation; nothing was run here)

## docs/src/what-mimlys-may-do.md

- **[7] `status` contacts a remote engine when two of the three conditions hold**
  - Line: 34-38
  - Says: "An engine elsewhere is refused unless all three hold: … the task's profile has `external = true`."
  - True:
    - The profile rule applies when a task starts (REQ-SEC-010).
    - `status` reads no profile. Once `policy.remote_backend_allowed` is set and a backend says `locality = "remote"`, `status` builds and probes that backend (`crates/mimlys/src/commands/status.rs:198-208`; `crates/mimlys/src/backends.rs:146-153`).
    - The probe lists the models and sends a one-token request whose text is "ok" (`crates/mimlys-model/src/openai.rs:405-425`, `:568-590`). No task content is sent.
  - Correction:
    - Make it "A task is refused an engine elsewhere unless all three hold."
    - Add: with the first two set, `mimlys status` still asks that engine whether it answers (its model list and a one-word request, never your task's content).
  - Status: confirmed

- **[8] "Nothing else" leaves out the macOS `xcrun` cache**
  - Line: 48
  - Says: "**Nothing else:** no installer, no service, no automatic update …"
  - True: on macOS with an Xcode selected, the runtime and `check` run `/usr/bin/xcrun --find <tool>` outside the sandbox. This makes the system's `xcrun` cache exist in the per-user temporary directory before the worker starts (`crates/mimlys-exec/src/confine/macos.rs:770-783`; external design §13.3).
  - Correction: add one sentence: on macOS with Xcode, mimlys runs `xcrun --find` for a fixed list of tools, so the system's own `xcrun` cache exists in your temporary directory. That file belongs to the system and is shared with every developer tool.
  - Status: confirmed

## docs/src/how-a-task-runs.md

- **[9] A wait for you does not stop the task's deadline**
  - Line: 128, 240, 416
  - Says: "a question does not expire" (128); "A wait for your decision does not expire." (240); "the request does not expire." (416)
  - True:
    - The request itself never expires, but the task's deadline keeps counting while it waits (REQ-TASK-009: downtime does not stop the clock).
    - The deadline is checked at the boundary before an approved action goes on. So a task you approve after its deadline halts `budget_deadline` at once (`crates/mimlys-core/src/runtime/loop_.rs:333-339`, which comes before `continue_approved` at `:381-386`).
    - `task resume --extend-deadline D` then runs the approved action.
  - Correction: keep "does not expire". At 416, add once (with a pointer to it from 128 and 240):
    - the task's deadline keeps counting while it waits;
    - a task you answer after its deadline halts `budget_deadline`;
    - `mimlys task resume <task> --extend-deadline D` continues it, and your decision is kept.
  - Status: confirmed

- **[10] `reject --note` on a plan can halt the task**
  - Line: 235-236
  - Says: "`mimlys reject <task> --note "…"` asks for another plan."
  - True: without `--halt`, the profile's `on_reject` decides. Under `on_reject = "halt"` the task halts (`crates/mimlys-core/src/runtime/control.rs:2312-2315`). The page's approval section already says this for actions (441-443).
  - Correction: "asks for another plan (or halts the task, under a profile whose `on_reject` is `halt`)".
  - Status: confirmed

- **[11] `completion_check_running` is never sent**
  - Line: 361
  - Says: "| `pending_user_item`, `completion_check_running`, `not_running` | wait for the pending item |"
  - True: no code produces `StateReason::CompletionCheckRunning`. The word is only defined and mapped (`crates/mimlys-core/src/rejection.rs:207`, `:266`, `:291`, `:320`, `:358`). The completion check runs inside the step, so no decision arrives while it runs.
  - Correction: take `completion_check_running` out of the row.
  - Status: confirmed

- **[12] A host tool writes only its task's workspace and temporary directory**
  - Line: 500-502
  - Says: "a host tool writes only the paths a `host_write` grant names"
  - True:
    - A host tool writes only inside its task's private workspace and temporary directory.
    - `host_read` and `host_write` grants are reserved and refused (`crates/mimlys/src/config.rs:308`, `HOST_PATH_GRANTS_RESERVED`).
    - RFC 021 (What writes to your project) decided this wording, and `what-mimlys-may-do.md:21` already uses it.
  - Correction: "a host tool writes only inside its task's workspace and temporary directory, never in your project".
  - Status: confirmed

- **[13] A completion check is refused for its effect too**
  - Line: 521-523
  - Says: "it must be a tool the task is granted and one the profile does not hold for approval."
  - True:
    - The check runs only when its validation authorizes it without approval (`crates/mimlys-core/src/runtime/loop_.rs:1535-1543`).
    - Approval can also be required by the effect: an external write, or a host write that cannot be undone (`crates/mimlys-core/src/effect.rs:66-74`).
    - Any other refusal of the action halts the task `policy`, with `completion_check_refused`. Examples: an argument out of bounds, `denied`, a budget.
  - Correction: "it must be a tool the task is granted that needs no approval (not in the profile's `approval_tools`, and not an external write), and whose arguments pass the checks every action passes; otherwise the task halts `policy`."
  - Status: confirmed

- **[14] A crash can leave a task `unknown_outcome`, not `recovered`**
  - Line: 555-556
  - Says: "the next command that writes restores the workspace to the snapshot before an interrupted write, and the task halts with `recovered`."
  - True: what happens to the action in flight depends on its effect (`crates/mimlys-core/src/recovery.rs:68-86`; `crates/mimlys-core/src/action.rs:794-806`; REQ-PERS-007):
    - a workspace write is restored, and the task halts `recovered`;
    - a read can safely run again, and the task halts `recovered`;
    - an external write, any host write, or an external read that is not repeatable halts the task `unknown_outcome`. Nothing is restored, and the action is named.

    Under a daemon with `recovery.auto_resume = true`, a cleanly recovered task returns to `running`.
  - Correction: after "halts with `recovered`", add: "or, when the action in flight could not be undone (an external write, a host write, an external read that is not repeatable), with `unknown_outcome`, naming the action: check what it did before you resume." Link `recovery.auto_resume` on Running as a daemon.
  - Status: confirmed

- **[15] Undoing a change in the task's own workspace is not shown**
  - Line: 586-591 (the "**Continue.**" paragraph). The only mention of `rollback --snapshot` on this page is at 714-716.
  - Says: nothing about restoring the task's own workspace.
  - True: `mimlys rollback <task> [--snapshot S]` restores the task's private workspace to a snapshot (the latest by default), when the task is not `running` or `recovering`. It does not ask, and the task's state does not change (`crates/mimlys-core/src/runtime/control.rs:716-735`; `docs/src/reference/cli.md:974-990`).
  - Correction: add a short paragraph under "Continue": `mimlys rollback <task> --snapshot S` puts the task's workspace back to a snapshot before you resume or promote. Your project is not touched. Link the `rollback` reference. Do not add whether the model is told of the rollback: that waits on the resumption notice, which is written elsewhere.
  - Status: confirmed

- **[16] `--extend-steps N` sets the limit; it does not add N**
  - Line: 588
  - Says: "takes `--extend-steps N` or `--extend-deadline D`"
  - True:
    - `--extend-steps N` makes N the new step limit. It is refused unless N is above the current limit and within the ceiling: "the step limit can only be raised" (`crates/mimlys-core/src/task.rs:919-948`).
    - `--extend-deadline D` sets the deadline to now + D. It is refused unless that is later than the current deadline (`crates/mimlys/src/commands/task.rs:196-205`; `crates/mimlys-core/src/task.rs:947-950`).
  - Correction: "takes `--extend-steps N` (the new step limit, above the current one) or `--extend-deadline D` (the deadline becomes D from now)".
  - Status: confirmed

- **[17] The page leaves a held fork that blocks the next page's example**
  - Line: 639 (and the page's end, 773)
  - Says: `mimlys --config "$config" task new retry --from-task "$task" --hold`, and nothing ends that fork.
  - True:
    - The held fork stays `created` and holds `mimlys-tryout/project`.
    - The next guide (`docs/src/several-tasks.md:104-124`) uses the same folder and `data_dir`, so its first `run --scope mimlys-tryout/project` is refused `conflict`: "is created and not started and holds an overlapping scope" (`crates/mimlys-core/src/runtime/control.rs:270-305`).
    - CI runs each page fresh, so it does not see this. A reader working in one folder does.
  - Correction: end the fork example with `mimlys --config "$config" task cancel <the fork>`, or end the page by removing `mimlys-tryout` as getting-started does.
  - Status: confirmed

## docs/src/several-tasks.md

- **[18] Who can write to the registry**
  - Line: 44-45
  - Says: "nothing else on your machine, a tool a task runs included, can write to it."
  - True: the registry is outside every confinement's write set. So a confined tool (a script, a module, a host tool) can neither forge an entry nor remove one. A program of yours outside mimlys can, as it can write your files (`docs/src/maintainers/threat-register.md:53`, THR-38, and its note at `:96`; `docs/src/running-as-a-daemon.md:468`).
  - Correction: "no tool that mimlys confines (a script, a module, a host tool) can write to it; a program you run yourself can, as it can write your files." Where an MCP server stands follows the decision on MCP servers, which is written elsewhere.
  - Status: confirmed

- **[19] "Answering, pausing and stopping from another terminal" without a daemon**
  - Line: 197
  - Says: "## Answering, pausing and stopping from another terminal"
  - True: without a daemon, a second terminal can look at a task that a `run` drives, but cannot pause it or answer it. The store is held, and a writing command waits one second and refuses (this page, 31-34). The section's text describes Ctrl-C in the same terminal, and decisions made after the `run` ended.
  - Correction: retitle it, for example "Answering, pausing and stopping a task". Or say in its first line: from another terminal only with a daemon, or after the command that ran the task has ended.
  - Status: confirmed

## docs/src/running-as-a-daemon.md

- **[20] When `daemon stop` ends an execution**
  - Line: 129
  - Says: "An execution is ended within two seconds."
  - True:
    - The stop asks for a pause at the next boundary.
    - A step still running 4 s after the stop (LIM-O1 − 1 s) is interrupted, if it can be undone.
    - Its execution then ends within LIM-O2 (2 s), so about six seconds after the stop (`crates/mimlys/src/daemon/server.rs:857-881`; `crates/mimlys-core/src/limits.rs:183`, `:289`).
    - This page says the same for closing the terminal (310-311).
  - Correction: "A step that can be undone and is still running four seconds after the stop is interrupted and rolled back; its execution ends within two seconds of that."
  - Status: confirmed

- **[21] After a daemon ends any way but `stop`, the line's tasks are left as they were**
  - Line: 428-430
  - Says: "the tasks that waited in line are left `created`, and `status` lists them as `not started`"
  - True: the line holds two kinds of task (`crates/mimlys-core/src/driver.rs:62-69`, `:198-206`):
    - resumes of tasks that are `created`, `paused` or `halted`, which stay as they were;
    - tasks waiting to be driven. These are `running` in the store, and the next start recovers them (`halted`).
  - Correction: "the tasks that waited in line are left as they were (`created`, `paused` or `halted`; `status` lists a `created` one as `not started`), and a task that waited to be driven is recovered by the next command that writes."
  - Status: confirmed

- **[22] The defect section: which commands recover, `unknown_outcome`, and the line**
  - Line: 438
  - Says: "`mimlys daemon start`, or any other command, finds it and halts it with the reason `recovered`. The tasks that waited in line are left `created`"
  - True:
    - Only a command that writes recovers. A command that only reads runs no recovery (REQ-PERS-013).
    - The halt is `recovered` or `unknown_outcome`, depending on the effect of the action in flight (`crates/mimlys-core/src/recovery.rs:68-86`).
    - The line's tasks are as in [21].
  - Correction: "`mimlys daemon start`, or any other command that writes, finds it and halts it `recovered` (or `unknown_outcome`, naming the action, when what was in flight could not be undone). The tasks that waited in line are left as they were, as when a daemon ends in any way but `stop`."
  - Status: confirmed

- **[23] Two commands are never sent again after a broken connection**
  - Line: 442-446
  - Says: "The command makes the connection again and sends the same request once more, under the same request id …"
  - True: two commands are not sent again:
    - `toolchain revoke --all`, because the daemon stops as it runs it (`crates/mimlys/src/daemon/transport.rs:344-352`, `once_only`);
    - `model probe`, because a cut probe was stopped and deleted what it made (`transport.rs:224-228`).

    Each says how to run it again.
  - Correction: add: "Two commands are not sent again: `model probe` (a cut probe stopped and removed what it made; ask again) and `toolchain revoke --all` (the daemon stops as it runs it). Each says how to run it again."
  - Status: confirmed

## docs/src/reference/storage.md

- **[24] On macOS the configuration lives in the data directory**
  - Line: 6, and the table at 16-37
  - Says: "on macOS, `~/Library/Application Support/mimlys`;" and the table lists no `config.toml`.
  - True: on macOS the configuration directory and the data directory are the same folder (`crates/mimlys/src/config.rs:1280-1282` and `:1574-1580`: both are `~/Library/Application Support`). `docs/src/uninstalling.md:59` says so.
  - Correction:
    - After line 6, add: "(on macOS your configuration file, `config.toml`, is in this folder too: removing the folder removes it)".
    - Add a table row: `config.toml`, "macOS only (default path): your configuration".
  - Status: confirmed

- **[25] The snapshot store holds a whole copy of the project from a task's start**
  - Line: 23 (the `snapshots/objects` row), 140-141; also 133-134
  - Says: "Each write action adds a snapshot before and after it" (23); "Snapshot objects grow with what tasks write." (140); "size the disk for one copy of your project per task you keep" (133-134)
  - True:
    - Creating a task takes a `base` snapshot of its workspace (`crates/mimlys-core/src/snapshot.rs:349-351`, taken at `crates/mimlys-core/src/runtime/control.rs:678`).
    - A snapshot writes an object for every file whose content the store does not already hold (`crates/mimlys/src/workspace/snapshot.rs:424-438`).
    - So the first task on a project costs its tree plus one full copy in `objects`. Later tasks on the same content share that copy.
  - Correction:
    - Row 23: "the first task on a project stores a copy of each of its files (the base snapshot); after that, each write action adds what it changed".
    - Line 140: "Snapshot objects hold one copy of each project content a task started from, and grow with what tasks write".
    - Lines 133-134: add "and one copy in the snapshot store for each project you work on". These lines sit in the paragraph on block sharing, which is written elsewhere; give this sentence to that rewrite if it reaches them first.
  - Status: confirmed

- **[26] The shape of `probe-results.json`**
  - Line: 34
  - Says: "The latest result of `mimlys model probe`, one entry for each backend"
  - True: the file is `{version: 1, backends: {<name>: {class, detail?, steps, model_ms_per_step?, transport?, model?, at}}}`. Only `model probe` writes it, atomically and owner-only (`crates/mimlys/src/probe_results.rs:1-44`).
  - Correction: give the shape in one line, or point to the `model probe` JSON row of the command-line reference for the entry's fields.
  - Status: confirmed

## docs/src/when-something-goes-wrong.md

- **[27] A socket path too long on macOS: the remedy named does not exist there**
  - Line: 181-187
  - Says: "## The daemon's socket path is too long (Linux, macOS)" … "Start from a shorter runtime directory, as the message says."
  - True:
    - The message names only `XDG_RUNTIME_DIR`, which is Linux's (`crates/mimlys/src/messages/daemon.rs:28-31`).
    - On macOS the registry, and the socket in it, is always `~/Library/Application Support/mimlys/run`. `XDG_RUNTIME_DIR` is not read there, and `data_dir` does not move it (`crates/mimlys/src/registry.rs:241-265`; the `MIMLYS_RUN_DIR` override is read only by a debug build, `:223-235`).
  - Correction: "On Linux, set `XDG_RUNTIME_DIR` to a shorter directory you own. On macOS the directory is under your home folder and cannot be moved: the path is too long only when your home folder's path is very long, and then the daemon cannot be used; run without one (`serve = "manual"`)."
  - Status: confirmed

- **[28] The defect section shows one of the two first lines**
  - Line: 203-206
  - Says: the first line of the message is "a panic of mimlys was not contained".
  - True: when a lock is found poisoned, the process ends with a different first line: "a lock was left by a panic and mimlys will not use what it guards". The second line and the exit code 101 are the same (`crates/mimlys-exec/src/panic_hook.rs:104-121`).
  - Correction: name both forms of the first line.
  - Status: confirmed

- **[29] "Recovered by the next mimlys command": a reading command recovers nothing, and the halt may be `unknown_outcome`**
  - Line: 210. The quoted message lines (205, 208) stay as the program writes them.
  - Says: "a task that was running is `running` in the store until the next `mimlys` command, or `mimlys daemon start`, which finds it and halts it with the reason `recovered`; `mimlys task list` shows it."
  - True:
    - Only a command that writes runs recovery. `task list` and other reading commands run none, and they show the task still `running` (REQ-PERS-013).
    - The halt is `recovered`, or `unknown_outcome` naming the action when what was in flight could not be undone (`crates/mimlys-core/src/recovery.rs:68-86`; REQ-PERS-007).
  - Correction: "…until the next `mimlys` command that writes (`mimlys task resume`, `run`, …), or `mimlys daemon start`, which finds it and halts it `recovered`, or `unknown_outcome` naming the action when what was in flight could not be undone: check what it did before you resume. Until then `mimlys task list` shows it `running`." After the quoted message, add: "'the next mimlys command' means the next one that writes."
  - Status: confirmed

- **[30] No section for a store that fails its integrity check**
  - Line: none; a new section near "`internal`" (189)
  - Says: nothing. A user gets "integrity violation: CONS-0x …" with the kind `internal`, whose advice is to report a defect.
  - True:
    - The check runs only when a command opens the store for writing (`crates/mimlys/src/app.rs:1116`, the one caller of `mimlys_persist::integrity::check`).
    - A failure is `AppError::Persistence`, kind `internal` (`app.rs:233`).
    - Commands that open the store read-only do not run the check.
    - A copy of the data directory made while mimlys is not running is a complete backup (`docs/src/reference/storage.md:43`).
  - Correction: add a short section, "integrity violation", that says:
    - the store breaks the consistency rule the message names;
    - commands that change tasks refuse;
    - reading commands (`task list`, `task show`, `events`, `task output`) still read it;
    - keep a copy of the data directory as it is, restore your last backup (link the backup sentence on Storage), and report it with the rule's name.

    The order at start (the integrity check after recovery) is written elsewhere. If that decision changes which commands run the check, follow it here.
  - Status: confirmed

## docs/src/upgrading.md

- **[31] Stop a running daemon before you replace the files; `daemon restart` starts a daemon**
  - Line: 8-17 (steps 2 to 4; the tested block at 12-15; the sentence at 17)
  - Says: "If a daemon runs, you will restart it at the end (step 4)." … "Install the new release, the same way you installed … replaced **together**"; then `mimlys daemon restart` for everyone, and "with no daemon running it just starts one, which is harmless."
  - True:
    - The archive install copies over the programs (`docs/src/install.md:77`, `:85`).
    - On Linux, `cp` onto a program that a process is running fails with `Text file busy`. GNU `cp` goes on with the other file, so `mimlys-worker` may be replaced and `mimlys` not. That is the mixed pair step 3 forbids. On Windows a running `.exe` cannot be overwritten.
    - Under `serve = "on_demand"` a daemon runs without the user starting it, and it stays while a task waits for the user (`crates/mimlys/src/daemon/server.rs:1091-1115`).
    - `cargo install --force` replaces by rename on Unix and is not affected.
    - With no daemon found, `restart` starts one (`crates/mimlys/src/daemon/command.rs:1418-1430`). From then on, every command goes through it, even under `serve = "manual"` (`crates/mimlys/src/main.rs:490-497`). That contradicts "Nothing changes until you start a daemon or ask for one" (`docs/src/running-as-a-daemon.md:13-14`).
  - Correction:
    - Step 2: "If a daemon runs (`mimlys daemon status`), stop it before you replace the files: `mimlys daemon stop`, which lists the tasks it paused. Until step 4, run no other mimlys command, and no task in another terminal."
    - Step 4: split the block. `mimlys --version` is for everyone. Then add "`mimlys daemon start` if you use a daemon, then `mimlys task resume` for each task the stop listed."
    - Replace "with no daemon running it just starts one, which is harmless" with "with no daemon running, `daemon restart` starts one: run it only if you use a daemon".
  - Status: as reported (the code paths are confirmed; the failure of `cp` onto a running program was checked on Linux and not run again for this list; Windows is likely, not checked)

- **[32] Without the worker, a task halts (the 0.17.1 note)**
  - Line: 31
  - Says: "`run_script`, `run_wasm` and host tools need it."
  - True: a task that calls one of them without the worker halts `tool_unavailable` (`crates/mimlys/tests/worker_missing.rs:127-131`).
  - Correction: add "a task that calls one of them without it halts `tool_unavailable`".
  - Status: confirmed

- **[33] 0.17.0's section: a crash does not leave every task `recovered`**
  - Line: 49
  - Says: "Run the next command, or `mimlys daemon start`: the tasks that were running are recovered, `halted` with `recovered`, as after any end of the process."
  - True: as in [14] and [29]. The halt is `recovered`, or `unknown_outcome` when the action in flight could not be undone. Only a command that writes recovers (`crates/mimlys-core/src/recovery.rs:68-86`; REQ-PERS-007, REQ-PERS-013).
  - Correction: "Run the next command that writes, or `mimlys daemon start`: the tasks that were running are recovered as after any end of the process (`halted` `recovered`, or `unknown_outcome` naming an action that could not be undone)." This is a guide page, not the CHANGELOG, so its released section may be corrected.
  - Status: confirmed

- **[34] "Proxy settings are not read" seems to contradict Configuration's "Proxies"**
  - Line: 52
  - Says: "TLS is as it was (ring, the built-in Mozilla roots, HTTP/1.1; the system's trust store and proxy settings are not read)"
  - True: the interpreter download builds its client without `no_proxy`. So it honours `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY` (`crates/mimlys/src/download.rs:199-205`), as `reference/configuration.md:648-650` says. A model backend never uses a proxy.
  - Correction: "the system's trust store and the operating system's proxy settings are not read; `interpreters install` honours the proxy environment variables, and a model backend never uses a proxy (Configuration, Proxies)".
  - Status: confirmed

## docs/src/uninstalling.md

- **[35] "The last mimlys command", then `mimlys status` after the programs are gone**
  - Line: 24 and 78
  - Says: "so this is the last mimlys command you run" (step 2); "`mimlys status` shows the data directory in use, before you remove it" (step 4, after step 3 removed the programs)
  - True: by step 4 the programs are gone, so the hint cannot be followed. `status` only reads, so it is safe to run earlier.
  - Correction: move the `mimlys status` hint to step 1 (note the data directory in use before you stop anything), and keep step 2's "last command" true.
  - Status: confirmed

- **[36] The Linux paths ignore `XDG_DATA_HOME` and `XDG_CONFIG_HOME`**
  - Line: 58-59 (the table) and 65 (`rm -rf ~/.local/share/mimlys ~/.config/mimlys`)
  - Says: the Linux data directory is `~/.local/share/mimlys`; the configuration is `~/.config/mimlys`
  - True: the defaults come from the platform's directories, which honour `$XDG_DATA_HOME` and `$XDG_CONFIG_HOME` (`crates/mimlys/src/config.rs:1280-1281`, `:1575-1580`). Storage already says so for the data directory (`docs/src/reference/storage.md:5`).
  - Correction:
    - Linux cells: "`$XDG_DATA_HOME/mimlys` when set, else `~/.local/share/mimlys`" and "`$XDG_CONFIG_HOME/mimlys` when set, else `~/.config/mimlys`".
    - Say that a file named by `--config` or `MIMLYS_CONFIG` is wherever you put it.
  - Status: confirmed

- **[37] On Windows, `Remove-Item -Recurse` without `-Force` stops at the read-only snapshot files**
  - Line: 72-73
  - Says: `Remove-Item "$env:LOCALAPPDATA\mimlys" -Recurse` and `Remove-Item "$env:APPDATA\mimlys" -Recurse`
  - True: every stored snapshot object is made read-only (`crates/mimlys-persist/src/snapshots.rs:362-368`, `set_readonly(true)`). On Windows that is the read-only attribute. PowerShell's `Remove-Item` refuses read-only items without `-Force`, so the snapshots, which are copies of project files, stay on disk. The book's own tidy-up uses `-Force` (`docs/src/getting-started.md:285`).
  - Correction: add `-Force` to both lines.
  - Status: confirmed

- **[38] "Three places, and no other" leaves out the macOS `xcrun` cache**
  - Line: 54
  - Says: "Three places, and no other:"
  - True: as in [8] (`crates/mimlys-exec/src/confine/macos.rs:770-783`).
  - Correction: after the table, add one line: on macOS with Xcode, the system's `xcrun` cache in your temporary directory holds entries mimlys asked for. It is the system's own file, shared with every developer tool, and you may leave it.
  - Status: confirmed

## docs/src/glossary.md

- **[39] Without the worker, a task halts**
  - Line: 63
  - Says: "without it those three cannot run, and `status` says why."
  - True: as in [5] (`crates/mimlys/tests/worker_missing.rs:127-131`).
  - Correction: add "a task that calls one of them halts (`tool_unavailable`)".
  - Status: confirmed

## docs/src/reference/cli.md

- **[40] `interpreters list` and `install` take no lock while a daemon serves the store**
  - Line: 24-26
  - Says: "Every command not named in the next two items takes the lock, `interpreters list` and `interpreters install` included."
  - True:
    - When a daemon serves the data directory, each writing command is sent to it and opened with `App::open_served`, which holds no lock (`crates/mimlys/src/main.rs:290-292`, `:340-341`, `:476-523`). `interpreters list` and `install` are among them.
    - `install` then writes the module into `<data_dir>/interpreters` from its own process: whole, by a rename.
    - REQ-PERS-014 is about who owns the store, and this does not touch it.
  - Correction: say the sentence holds with no daemon. With a daemon, the commands that change tasks go through it, and `interpreters list` and `install` run beside it without the lock (`install` writes the module whole).
  - Status: confirmed

- **[41] The reading commands start the configured tool servers**
  - Line: 30-32
  - Says: "They change nothing, not even a file: no recovery, no reaping of a leftover worker, no migration, no `runtime.started` event."
  - True:
    - When the data directory exists, `status` starts every configured MCP server to list its tools, then stops it (`crates/mimlys/src/commands/status.rs:482-506`).
    - On macOS with an Xcode selected, it also fills `xcrun`'s cache outside the store (`status.rs:442`).
    - Nothing in the store changes.
  - Correction: "They change nothing in the store." Then say that `status` starts each configured server to list its tools and stops it again. A server with effects of its own (a lock, a write) therefore sees one more start.
  - Status: confirmed

- **[42] A usage error under `--json` prints no JSON**
  - Line: 63-65 (and the exit-code row at 76)
  - Says: "`--json`: print one JSON value on standard output instead of text."
  - True: a command line that does not parse ends in the argument parser before `--json` is read (`crates/mimlys/src/main.rs:105-106`, `Cli::parse()`). Its text goes to standard error, standard output stays empty, and the exit code is 2. No decision says otherwise.
  - Correction: add that a usage error (exit code 2) prints its text on standard error and no JSON, even under `--json`.
  - Status: confirmed

- **[43] A short snapshot or promotion id is resolved differently**
  - Line: 94-98, and 1008
  - Says: "An action, a grant, an approval request, a snapshot and a promotion are named the same way, by an id or four characters or more of it." At 1008: "A snapshot or promotion that does not match, or matches several." (no kind)
  - True: for a snapshot or a promotion (`rollback --snapshot`, `rollback --promotion`, `--from-snapshot`):
    - a text of fewer than four characters matches only a whole id, so it is `not_found` ("nothing starts with …"), not `invalid_request`;
    - several matches are `invalid_request` (`crates/mimlys/src/commands/rollback.rs:113-133`; `crates/mimlys/src/commands/run.rs:72`; the kinds at `crates/mimlys/src/app.rs:251-254`).
  - Correction:
    - Say that for a snapshot or a promotion, a text of fewer than four characters is `not_found` unless it is a whole id.
    - At 1008, give the kinds: no match is `not_found`, several matches are `invalid_request`.
  - Status: confirmed

- **[44] `init` with no terminal and no flags writes the file**
  - Line: 231-238 (the options say nothing of this case) and 248-252 (the Refused list)
  - Says: "Refused (`invalid_request`, nothing written) … With no terminal and no `--model`: no `--yes` either …"
  - True:
    - With no `--engine` and no `--url`, `init` answers "none yet". It writes the commented template with `[backends.default]` commented out, says `engine: "none"`, and exits 0 (`crates/mimlys/src/commands/init.rs:398-414`).
    - The refusal for no `--model` and no `--yes` applies only once an engine is known (`init.rs:417-431`).
    - The help says the same (`crates/mimlys/src/cli.rs:261-263`), and so does the decision (external design §19.6).
  - Correction:
    - Under the options, add: "Without a terminal and with no flag, it writes the commented template, with no model yet (exit code 0)."
    - Make the refusal read: "With `--engine` or `--url`, no terminal and no `--model`: …".
  - Status: confirmed

- **[45] The order of `status`'s lines**
  - Line: 285 ("Prints, in this order"), with item 3 (331-339, the `warning:` lines) and item 5 (the clauses)
  - Says: the context `warning:` lines come under the backends (item 3); the tier and the clauses come right after the effort levels (item 5).
  - True: the program prints, in this order (`crates/mimlys/src/commands/status.rs`, `run`, the output block from about line 382):
    - after the effort levels: the tier line, then the context warnings;
    - then the store and the machine view;
    - then the configuration file and the engine version;
    - only then the lines of each clause and `clause C cpu`.
  - Correction: give the order the program prints: the headline, version and mode, backends, effort levels, tier, context warnings, store, machine view, configuration file, engine version, clauses, interpreters, host tools, servers and tasks. Or drop "in this order".
  - Status: confirmed

- **[46] Which probe classes say how the probe ended**
  - Line: 447-449
  - Says: "The class is `acts`, `incomplete`, `plans_only` or `no_structured_call`; the last two with `incomplete` carry how the probe ended …"
  - True: only `incomplete` and `plans_only` carry a detail. `acts` and `no_structured_call` carry none (`crates/mimlys/src/probe/classify.rs:129-160`). The help and this page's own JSON row (1626) agree with the code.
  - Correction: "`incomplete` and `plans_only` also say how the probe ended (…)".
  - Status: confirmed

- **[47] An unknown backend in `model probe` is `invalid_request`**
  - Line: 465
  - Says: "An unknown backend (`not_found`), …"
  - True: `config.backend(name)` returns a configuration error with the key `backends` (`crates/mimlys/src/probe.rs:145`; `crates/mimlys/src/backends.rs:257-262`). That is `invalid_request` with `detail.parameter: "backends"` (`crates/mimlys/src/app.rs:224`, `:309`). Every unknown backend name is a configuration error, and no decision names another kind.
  - Correction: "An unknown backend (`invalid_request`, `detail.parameter: "backends"`; the message names the configured ones)".
  - Status: confirmed

- **[48] Three refusals of `run` and `task new` are not listed**
  - Line: 527-547 (the Refused list)
  - Says: nothing about these three.
  - True: each is refused when the task is created:
    - a scope larger than LIM-W1 or LIM-W2: `invalid_request`;
    - a scope inside the data directory, or one that contains it: `invalid_request` (`crates/mimlys-core/src/runtime.rs:373-377`; `crates/mimlys-core/src/spi.rs:640-645`);
    - `--from-task` naming a task that is neither ended nor halted: `state` (`crates/mimlys-core/src/runtime/control.rs:483-493`).
  - Correction: add the two scope refusals to the `invalid_request` item. Add: "`--from-task` of a task that has not ended and is not halted (running, waiting, paused, created): `state`."
  - Status: confirmed

- **[49] `task resume --extend-steps N` sets the limit**
  - Line: 698-699
  - Says: "`--extend-steps N`: raise the step budget (from `halted`)." "`--extend-deadline D`: move the deadline (from `halted`)."
  - True: as in [16]. Both are allowed only after a halt for the step budget or the deadline (`crates/mimlys-core/src/task.rs:924-950`; `crates/mimlys/src/commands/task.rs:196-205`).
  - Correction:
    - "`--extend-steps N`: the new step limit, above the current one and within the ceiling (after a halt for the step budget or the deadline)."
    - "`--extend-deadline D`: the deadline becomes D from now, later than the current one (same)."
  - Status: confirmed

- **[50] `task cancel` can be refused `conflict`**
  - Line: 725-737 (no Refused list)
  - Says: nothing about a refusal.
  - True: when a step is in flight and does not end within LIM-O19 of the request to stop it, the cancel is refused `conflict`: "the task was not cancelled; the request stays … cancel again" (`crates/mimlys-core/src/runtime/control.rs:1324-1333`; `crates/mimlys-core/src/limits.rs:302-307`).
  - Correction: add **Refused**: "A step in flight that does not end within LIM-O19: `conflict`, and the task is not cancelled; the step ends when it can, then cancel again."
  - Status: confirmed

- **[51] `task delete` ends the reversal of the task's promotions**
  - Line: 789-791
  - Says: "Remove a finished task's workspace, snapshots and outputs after showing what goes."
  - True:
    - The deletion also removes the backups of the task's promotions, so `rollback --promotion` is no longer possible.
    - The plan says so before it asks: "those promotions can no longer be reversed" (`crates/mimlys/src/messages.rs:1975-1980`).
    - Under `--yes`, the plan is still printed, but nothing waits for it to be read.
  - Correction: add that the task's promotion backups go too, so its promotions can no longer be reversed, and that `--yes` does not wait for the plan to be read.
  - Status: confirmed

- **[52] Which revokes ask an approval again**
  - Line: 850-852
  - Says: "a grant from another terminal, or a revoke of a grant the action did not use, asked the request again under a new id"
  - True: only revoking a `tool` grant for another tool asks again. Revoking a grant of any other kind (`network`, `host_tool`, …) rejects the pending action `denied`, failing closed (`crates/mimlys-core/src/runtime/control.rs:1877-1891`, `:1925-1955`).
  - Correction: "or a revoke of a tool grant for another tool"; and say that revoking a grant of another kind (such as `network` or `host_tool`) rejects the pending action.
  - Status: confirmed

- **[53] `approve` and `reject` on a task that a release before 0.16 left half written**
  - Line: 847-859 (the Refused part)
  - Says: nothing about this case.
  - True: on a task left waiting for a decision already made, `approve` and `reject` are refused `state`, and the refusal names `mimlys task cancel <task>` (`crates/mimlys-core/src/runtime.rs:123-133`). Only `upgrading.md` says so.
  - Correction: add "A task that a release before 0.16 left waiting for a decision already made: `state`, naming `task cancel` (see Upgrading)."
  - Status: confirmed

- **[54] "`revoke` revokes a grant at once"**
  - Line: 908-909
  - Says: "`revoke` revokes a grant at once."
  - True: a revoke, like a grant, waits for the step in flight to end, and its client says that it waits (`crates/mimlys-core/src/runtime/handler.rs:214-219`; external design §4).
  - Correction: "`revoke` revokes a grant once the step in flight, if any, has ended (it says that it waits); from then on no new action runs under it."
  - Status: confirmed

- **[55] `rollback --promotion` at a terminal asks before it overwrites edited paths**
  - Line: 1006-1007
  - Says: "A path edited since the promotion refuses the reversal unless `--overwrite-edited` (`conflict`, `detail.paths`)."
  - True:
    - At a terminal, and not under `--json`, a second question follows the first confirmation: whether to overwrite the edited paths. A yes overwrites them (`crates/mimlys/src/commands/rollback.rs:53-63`, `REVERT_OVERWRITE_CONFIRM`).
    - The `conflict` refusal comes when that question is not asked (no terminal, or `--json`) or is answered no.
  - Correction: say that at a terminal you are asked whether to overwrite them. Without a terminal, or under `--json`, only `--overwrite-edited` allows it; otherwise the reversal is refused (`conflict`, `detail.paths`).
  - Status: confirmed

- **[56] What `daemon start` itself prints, and how long it waits**
  - Line: 1073-1077 (Prints)
  - Says: only what `serve = "on_demand"` does for another command.
  - True:
    - `daemon start` prints "the daemon (pid N) started (mimlys V), serving at SOCKET".
    - If a daemon already runs, it says so ("… is running already …"), and the command succeeds (`crates/mimlys/src/daemon/command.rs:510-525`, `:811-837`; `crates/mimlys/src/messages/daemon.rs:164-174`).
    - It waits up to two minutes for the daemon to answer (LIM-O23, `crates/mimlys-core/src/limits.rs:177`).
  - Correction: add these three to Prints. The JSON shape is written elsewhere.
  - Status: confirmed

- **[57] Refusals of the toolchain and interpreter commands that are not listed**
  - Line: 1206 (grant `--yes`), 1212-1225 (revoke, no Refused part), 1220 (revoke `--yes`), 1258-1260 (the Refused part of `--all`), 1285-1288 (the Refused part of `interpreters install`)
  - Says:
    - grant: "`--yes`: apply without asking";
    - revoke has no Refused part;
    - `--all` refuses only "A path with `--all`";
    - install: "A download that still fails, or whose file is not the pinned build: `unavailable`, component `download`."
  - True:
    - `toolchain grant` and `toolchain revoke <path>`, without a terminal and without `--yes`, change nothing and exit 0, reason `not_confirmed` (`crates/mimlys/src/commands/toolchain.rs:166-170`, `:197-201`).
    - `toolchain revoke <path>` refuses a directory mimlys itself needs, and a path that is not a directory. Both are `invalid_request` (`toolchain.rs:134-147`).
    - `toolchain revoke --all` without a terminal (or under `--json`) and without `--yes` is refused `invalid_request`, and nothing changes (`toolchain.rs:270-282`).
    - `interpreters install --from FILE` with a file that is not the pinned build, or that is too large, is `invalid_request` (`crates/mimlys/src/commands/interpreters.rs:103-111`). Only the download case is `unavailable`, component `download`.
  - Correction: add each of these to its command's section. The JSON shapes are written elsewhere.
  - Status: confirmed

- **[58] Stop signals: closing the terminal is one too**
  - Line: 1392-1393
  - Says: "Ctrl-C, and SIGTERM on Unix, is a stop signal."
  - True: where this process drives the task, closing its terminal is a stop signal too: SIGHUP on Unix, the console's close on Windows. A process that follows a task a daemon owns listens for neither, and the task goes on in the daemon (`crates/mimlys/src/follow.rs:811-841`; REQ-CLI-005; `docs/src/running-as-a-daemon.md:308-316`).
  - Correction: "Ctrl-C, SIGTERM on Unix, and, when this command drives the task itself, closing the terminal (SIGHUP on Unix, the console's close on Windows) are stop signals. Under a daemon, closing the terminal ends only the command."
  - Status: confirmed

- **[59] A signal that meets a task already over says nothing**
  - Line: after 1442-1447 (the pause lines)
  - Says: nothing about this case.
  - True: when the task has ended, or was deleted, by the time the signal reaches it:
    - no pause line is printed;
    - a second signal prints no cancel line and sends nothing;
    - the command reports how the task itself ended (`crates/mimlys/src/follow.rs:1828-1870`, the REQ-CLI-005 test that holds it).
  - Correction: add one sentence: "If the task has already ended, or was deleted, when the signal reaches it, no pause line is printed and a further signal does nothing; the command reports how the task ended."
  - Status: confirmed

- **[60] Some `?` marks disagree with what is written**
  - Line: 1612 (the rule), 1732-1734 (the `status` backends), 1635 (`status --storage`), 1629 (the "also carry" row)
  - Says: "A field marked `?` is left out when it has no value." The rows mark `model_listed?`, `structured_output?`, `detail?` and `filesystem: {name?, …}`, and give `unreadable` no mark.
  - True:
    - `model_listed`, `structured_output` and `detail` are written as `null` (`crates/mimlys/src/backends.rs:271-289`, no `skip_serializing_if`).
    - `filesystem.name` is written as `null` (`crates/mimlys/src/storage.rs:57-63`).
    - `unreadable` is left out when there is none (`crates/mimlys-core/src/runtime/control.rs:83-85`).
  - Correction: drop the `?` from `model_listed`, `structured_output`, `detail` and `name`, and say they are `null` when unknown. Mark `unreadable?`.
  - Status: confirmed

- **[61] The `task prune` row describes only a run that went ahead**
  - Line: 1636 (the row) and the `task prune` document section (1812-1830)
  - Says: `freed_bytes`, `untouched`, `left`, `no_task_removed` and `no_task_left` as always present; `failed?`
  - True (`crates/mimlys/src/commands/prune.rs:369-408`, `:465-476`):
    - When nothing matched, or the plan was not confirmed, the value is `{tasks, no_task, total_bytes, deleted: [], confirmed: false, audit}`, without those keys.
    - When nothing was found at all, `audit` is absent too.
    - In a run that went ahead, `failed` is `null`, not absent.
  - Correction: give the two shapes:
    - the plan alone: `confirmed: false`, no outcome keys, and no `audit` when nothing was found;
    - the outcome: `confirmed: true`, with `failed` `null` when nothing failed.
  - Status: confirmed

- **[62] The task record's fields are listed only in part**
  - Line: 1646-1656
  - Says: "The first row's `task` is the task record: `state` …, `counters`, `budgets`, `versions` …, `scope` and `profile`."
  - True: the record also has `task_id`, `goal`, `created_at`, `updated_at`, `deadline`, `pause_requested`, `pending`, `completion_check?` and `forked_from?` (`crates/mimlys-core/src/task.rs:479-528`). A script finds a fork's source through `forked_from`.
  - Correction: list these fields too, with `completion_check` and `forked_from` marked `?`.
  - Status: confirmed

- **[63] The document of a request that took effect earlier, on a task deleted since**
  - Line: the JSON table (1614-1642); no row names it
  - Says: nothing.
  - True:
    - When a repeated request finds that it took effect earlier and the task has since been deleted, some commands print a different value instead of their row: `{applied: true, gone: true, request: <verb>, task_id}`.
    - Those commands are `grant`, `revoke`, `promote` and both forms of `rollback`. It is success, exit code 0 (`crates/mimlys/src/commands.rs:107-122`; called from `grant.rs:45`, `revoke.rs:34`, `promote.rs:96`, `rollback.rs:73` and `:102`).
    - External design §4 describes the case.
  - Correction: add this shape under the table, and name the commands that can print it.
  - Status: confirmed

- **[64] `detail` keys and reasons the page does not name**
  - Line: 1903-1906 (`invalid_request`), 1914-1927 (`denied`), 1929 (`conflict`'s `detail.paths`)
  - Says: `invalid_request` names no detail key; the `denied` bullet reads as a complete list of reasons; `detail.paths` is "the files of a promotion or a rollback that you edited".
  - True:
    - A configuration error (`invalid_request`) carries `detail.parameter`, the key that failed (`crates/mimlys/src/app.rs:309`).
    - A grant or an action that the policy refuses is `denied`, with no `detail.reason` (`crates/mimlys-core/src/runtime.rs:156-159`, `:342`).
    - A failed promotion carries `detail.kept` (the paths left as they are, because they were edited since) beside `detail.paths`. It is `conflict` for a refused plan, else `internal` (`runtime.rs:356-360`, `:424-432`).
  - Correction:
    - Add `detail.parameter` to `invalid_request`.
    - Add to `denied`: "a grant or an action beyond the policy or the ceiling, with no `detail.reason`".
    - Add `detail.kept` beside `detail.paths` for a failed promotion.
  - Status: confirmed

## docs/src/reference/configuration.md

- **[65] The file is TOML 1.0**
  - Line: 3
  - Says: "mimlys reads one TOML file."
  - True: the parser is the `toml` 0.8 crate (`Cargo.toml:78`), which reads TOML 1.0. What TOML 1.1 adds is refused, and the ROADMAP waits on TOML 1.1 (`ROADMAP.md:13`).
  - Correction: "mimlys reads one TOML 1.0 file (what TOML 1.1 adds is refused)."
  - Status: confirmed

- **[66] "Every key is shown with its default" does not hold for the example sections**
  - Line: 12-13
  - Says: "Every key is shown with its default, or commented out when it has none."
  - True:
    - The block also holds uncommented examples that have no default: `script = "decisions.json"` (26), `[host_tools.cargo_test]` (91-104), `[servers.rypsok]` with two tools (106-122), and `[interpreters.javascript]` with `module = "/path/to/qjs-wasi.wasm"` and a `sha256` (124-127).
    - Copied as is, the file stops every command unless `BRAVE_API_KEY` is set, because secrets are resolved at load (this page, 178-181; `crates/mimlys/src/config.rs:1326-1342`).
    - The interpreter override makes `run_script` unusable (`config.rs:1205-1226`).
  - Correction: "Every key that has a default is shown with it. The sections for a host tool, an MCP server and an interpreter, and the fake backend's `script`, are examples to adapt, not defaults: copied as they are, the server needs `BRAVE_API_KEY` set, and the interpreter section points at a file that does not exist."
  - Status: confirmed

- **[67] Relative paths, and `~` on Windows**
  - Line: 165-167
  - Says: "`~` means your home folder … in the values of a `[host_tools.<name>]` … Nowhere else in the file is `~` expanded."
  - True:
    - Paths are used as written. `data_dir`, a fake backend's `script`, `[interpreters] module` and `file:` secrets are relative to the folder of the process that reads them (`crates/mimlys/src/config.rs:1574-1577`, and the code that reads each). So a relative `data_dir` gives a different store in each folder, and a daemon keeps the folder it started in.
    - An MCP server runs with the data directory as its working directory (`config.rs:447`). So a relative path in its `args` is read from there.
    - `~` is expanded only as `~` or `~/…` (`config.rs:311-318`). On Windows `~\…` is left as written.
  - Correction: add one sentence: "Every other path is used as written: a relative one is read from the folder you run mimlys in (an MCP server's arguments from the data directory). Write absolute paths. On Windows write `~/`, not `~\`."
  - Status: confirmed

- **[68] Two defaults are not in the register**
  - Line: 182-183, 508, and 227 (the `temperature` row)
  - Says: "Every default is a value of the limits register." (182); the ceiling's `max_steps` row: "200 … 1–1000, [LIM-T1]" (508)
  - True:
    - The ceiling's `max_steps` default is the literal 200 (`crates/mimlys-core/src/policy.rs:312`), while LIM-T1's default is 40 (`docs/src/maintainers/limits-and-defaults.md:33`).
    - `temperature = 0.0` (`crates/mimlys/src/config.rs:733-735`; its range at `crates/mimlys/src/backends.rs:140`) has no row.
    - REQ-CFG-002 says every default is the register's.
  - Correction: once the register has the two rows ([165]), link the new row at 508 instead of LIM-T1, and link `temperature`'s row at 227. Line 182 then holds.
  - Status: confirmed

- **[69] `mimlys check` does not print the policy resolved**
  - Line: 186-187
  - Says: "`mimlys check` validates the file and prints it resolved."
  - True:
    - `check` prints the parsed configuration (`crates/mimlys/src/commands/check.rs:55`, `Config::to_toml`).
    - `[runtime]`, `[backends.*]`, `[sandbox]`, `[workspace]` and `[logging]` come out with their defaults filled in.
    - `[policy]` comes out as written. Each of its keys is left out when absent (`config.rs:807-896`), so no shipped profile, no ceiling and no default exclusion is shown.
    - The decision says only "`mimlys check` validates and exits" (REQ-CFG-001; RFC 010 item 2).
  - Correction: "`mimlys check` validates the file and prints it with each default filled in, except `[policy]`, which it prints as you wrote it: the shipped profiles, the ceiling and the exclusion lists are not shown."
  - Status: confirmed

- **[70] "A halt for any other reason has no `halt_detail`" contradicts the same page**
  - Line: 441
  - Says: "A halt for any other reason has no `halt_detail`."
  - True: a halt `backend_unavailable` carries `backend_not_configured` or `backend_unusable` (this page, 392-396; `crates/mimlys-core/src/task.rs:95-133`; `crates/mimlys-core/src/runtime.rs:680-697`).
  - Correction: "A halt `backend_unavailable` has one too (above); a halt for any other reason has none."
  - Status: confirmed

- **[71] A profile's `host_tools` are checked against the ceiling, not the declarations**
  - Line: 551, 557
  - Says: "every `host_tools` entry must be a declared host tool" (551); the range "declared host tools" (557)
  - True:
    - The check is against `ceiling.host_tools` (`crates/mimlys-core/src/policy.rs:400-409`). `[policy.ceiling] host_tools` sets that list, and every declaration adds its name to it (`crates/mimlys/src/config.rs:960-969`; this page, 504).
    - So a name that is in the ceiling but has no `[host_tools.<name>]` still loads. A profile may list it, and its grant offers no tool.
    - External design §13.5 says a declaration admits the name, not that only a declaration may.
  - Correction:
    - At 551: "every `host_tools` entry must be in the ceiling's `host_tools`, to which each declaration adds its name; a name with no declaration gives a grant that offers nothing".
    - At 557, the range: "within the ceiling's `host_tools`".

    If the loader is later made to refuse a ceiling name with no declaration, this item goes. The error text "is not a declared host tool" is the code's.
  - Status: confirmed

- **[72] The rule for an `allowed_args` literal is not the rule for a pattern**
  - Line: 600-601
  - Says: "Without `allow_paths`, an `allowed_args` literal, or an `arg_pattern` that names `/` or `\.`, is refused at load as well."
  - True:
    - A pattern is refused when it names `/` or `\.` (`crates/mimlys-core/src/host_tool.rs:296-307`).
    - A literal is refused when it names a path outside the workspace: a `..` component, or a start with `/`, `\`, `~` or a drive (`host_tool.rs:308-316`). So `src/lib.rs` is accepted.
    - The `allow_paths` row (595) states the literal rule correctly.
  - Correction: "Without `allow_paths`, an `allowed_args` literal that names a path outside the workspace (as `allow_paths` says), or an `arg_pattern` that contains `/` or `\.`, is refused at load as well."
  - Status: confirmed

- **[73] `sha256`'s range is checked at load only for an added language**
  - Line: 658
  - Says: the range is "64 hexadecimal characters"
  - True:
    - The length and the digits are checked only for a language mimlys does not ship (`crates/mimlys/src/config.rs:1245-1250`).
    - An override of the shipped `javascript` is taken as written (`config.rs:1211-1214`). The worker then refuses a module whose hash differs, and `status` shows it.
  - Correction: the range: "64 hexadecimal characters; checked at load for an added language; for a shipped language a wrong value is refused when the module is loaded, and `status` says so".
  - Status: confirmed

## docs/src/reference/decisions-and-tools.md

- **[74] `argument_not_allowed` carries `argument` and `value`, or `max`**
  - Line: 94-96
  - Says: "also carries `argument` (its position), `value` (the refused argument) and `max`"
  - True: a refused argument carries `argument` and `value`. Too many arguments carry `max` alone (`crates/mimlys-core/src/rejection.rs:690-716`). External design §6.4 says "or".
  - Correction: "carries `argument` (its position) and `value` (the refused argument) when one argument is refused, or `max` (how many may be added) when there are too many".
  - Status: confirmed

- **[75] `delete_path`'s two refusals**
  - Line: 122 (the row)
  - Says: "`delete_path` | `path`, `recursive?` | …"
  - True: it refuses the workspace root (`is_root`), and a directory that is not empty unless `recursive: true` (`not_empty`) (`crates/mimlys-exec/src/builtin/delete_path.rs:25-41`).
  - Correction: add to the row, or below the table: "`delete_path` never deletes the workspace root (`is_root`), and needs `recursive: true` for a directory that is not empty (`not_empty`)".
  - Status: confirmed

- **[76] After a cut line, `read_file`'s next read skips the rest of that line**
  - Line: 153-155
  - Says: "so the next read starts at the line after `line_range`."
  - True: when the cut falls inside a line, `line_range` ends on that partial line (`crates/mimlys-exec/src/builtin/read_file.rs:96-105`). A read that starts at the next line skips the rest of it. A single line longer than what fits can never be read whole.
  - Correction: "`line_range` includes the last line even when it was cut; to read the rest of a cut line, start the next read at the last line of `line_range`. A single line longer than what fits cannot be read whole with `read_file`."
  - Status: confirmed

- **[77] The observation's `cause` is an object**
  - Line: 267 (and the example at 247)
  - Says: "`cause` | `null`, or when failed: `tool_error`, `timeout`, …"
  - True: `cause` is written as an object tagged by `cause`, for example `{"cause": "tool_error", "detail": "exit_code:1"}`. It carries `limit` for `resource_exhausted`, and `detail` for `tool_error` and `sandbox_fault` (`crates/mimlys-core/src/action.rs:625-650`; `crates/mimlys-core/src/runtime/context.rs:832-840`).
  - Correction: "`null`, or when failed an object whose `cause` is one of … (with `detail` for `tool_error` and `sandbox_fault`, and `limit` for `resource_exhausted`)".
  - Status: confirmed

- **[78] "The four write tools" names three**
  - Line: 287-288
  - Says: "the four write tools (`write_file`, `replace_in_file`, `delete_path`)"
  - True: three built-in file tools are `workspace_write` (`crates/mimlys-exec/src/builtin.rs:83-92`; this page's table, 118-122).
  - Correction: "the three write tools". The rest of this paragraph, about the dependency step, is written elsewhere.
  - Status: confirmed

## docs/src/reference/external-tools.md

- **[79] The first search needs its domains in the ceiling**
  - Line: 48-67 (the configuration block), 109-119
  - Says: the block has no `[policy.ceiling]`; 117-118 say "a `network` grant can only name a domain the ceiling allows (`policy.ceiling.network_domains`)".
  - True:
    - A `network` grant whose domains are not within `ceiling.network_domains` is refused (`crates/mimlys-core/src/policy.rs:116-121`).
    - The shipped list is empty (`policy.rs:308`).
    - The key is merged on its own, and the rest of the ceiling is kept (`crates/mimlys/src/config.rs:949-950`).
  - Correction: add `[policy.ceiling]` with `network_domains = ["doc.rust-lang.org", "blog.rust-lang.org"]` to the block, with a comment that a `network` grant may name only these.
  - Status: confirmed

- **[80] A tool the server lists but the file does not declare needs the ceiling before any grant**
  - Line: 99-103
  - Says: "without them a tool the server lists is still imported, but as `external_write`, not idempotent, and approval is required for every call."
  - True: only a declaration admits a tool to the ceiling (`crates/mimlys/src/config.rs:478-500`). An undeclared tool can be granted only if `policy.ceiling.tools` names it (`crates/mimlys-core/src/policy.rs:107`). It then runs with those defaults, and `check` warns.
  - Correction: "without them a tool the server lists is imported but is outside the ceiling: no grant can name it unless `policy.ceiling.tools` does, and then it runs as `external_write`, not idempotent, with approval for every call (`check` warns)."
  - Status: confirmed

- **[81] What an input schema and an output schema may use**
  - Line: 182, 185-187
  - Says: "unavailable   rypsok.odd: schema_unsupported:x:anyOf" and "an example of a tool a server lists and mimlys refuses"
  - True:
    - An input parameter may not use `anyOf`, `oneOf`, `allOf`, `$ref`, `not` or `patternProperties` (`crates/mimlys-mcp/src/import.rs:314-326`).
    - An output schema accepts `anyOf`, `oneOf` and a local `$ref` (`#/$defs/…`, `#/definitions/…`) (`crates/mimlys-core/src/schema.rs:502-515`, `:644-645`).
  - Correction: after 187, add: "The example is an input schema: a parameter may not use `anyOf`, `oneOf`, `allOf`, `$ref`, `not` or `patternProperties`. An output schema may use `anyOf`, `oneOf` and a local `$ref`."
  - Status: confirmed

## docs/src/reference/host-tools.md

- **[82] The read set holds `<data>/tmp` and every declared tool's `read_paths`**
  - Line: 143, 469-474, 600-604
  - Says: 143: "with only `read_paths` and the system directories visible"; 469: "Only the paths you declare in `read_paths` and the system's directories"; 600: "The read set is the union of the declared paths, mimlys's own `interpreters` directory, …"
  - True: the read set holds (`crates/mimlys/src/app.rs:548-557`; external design §13.3):
    - `<data>/interpreters`, and `<data>/tmp` read-only;
    - each configured module and the worker binary, as files;
    - the system directories;
    - the `read_paths` of every declared host tool, not only the tool that runs.
  - Correction:
    - At 143 and 469: "the read set (every declared tool's `read_paths`, not only its own, and the system directories; see What `toolchain list` shows)".
    - At 600: add "`<data>/tmp` (read-only)".
  - Status: confirmed

- **[83] The argument check reads the text, not the file system**
  - Line: 152-161
  - Says: the heading "No argument names a path outside the workspace"; "The rule holds on every platform, whatever `arg_pattern` admits."
  - True: the check refuses only the listed forms: a `..` component, or a start with `/`, `\`, `~` or a drive, in the argument and its parts. `@/etc/x`, `file:///etc/x` or `-Wl,/x` pass it (`crates/mimlys-core/src/host_tool.rs:152-190`). The confinement is the boundary, as 175-178 says for `allow_paths`.
  - Correction: a heading that says what the check is, such as "Arguments that look like paths are refused". Add: "The check reads the text, not the file system; what an argument can reach is decided by the confinement."
  - Status: confirmed

- **[84] Output past 4 MiB**
  - Line: none; add it near 825-831
  - Says: nothing on this page.
  - True: each stream is captured up to LIM-H4 (4 MiB). The rest is read and thrown away, and the tool keeps running. The cut is reported with `output_truncated{captured_bytes}` (`crates/mimlys-exec/src/host_tool.rs:598-648`).
  - Correction: "Each output stream keeps its first 4 MiB (LIM-H4); the rest is discarded, the tool is not stopped for it, and the observation's notice `output_truncated` says how much was kept."
  - Status: confirmed

- **[85] Non-dumpable is Linux only**
  - Line: 567-580
  - Says: "The runtime and the worker mark themselves non-dumpable at start …"
  - True: `harden_process` works on Linux only. Elsewhere it does nothing (`crates/mimlys-exec/src/confine.rs:610-631`). REQ-CONF-012 is written for Linux.
  - Correction: "On Linux, the runtime and the worker mark themselves non-dumpable …"; on macOS and Windows they do not (the macOS residual is at 460-465).
  - Status: confirmed

## docs/src/maintainers/contract.md

- **[86] "By `SIGABRT`" holds on Unix only**
  - Line: 21
  - Says: "ends the process with 101, or by `SIGABRT` when its ending is held up for more than five seconds"
  - True: after five seconds the watchdog calls `std::process::abort()` (`crates/mimlys-exec/src/panic_hook.rs:62`, `:150-156`). That is `SIGABRT` on Linux and macOS. On Windows it is a fail-fast exit status, not a signal. `docs/src/reference/cli.md:88` and `docs/src/when-something-goes-wrong.md:212` already say so.
  - Correction: "or is aborted (by `SIGABRT` on Linux and macOS) when its ending is held up for more than five seconds".
  - Status: confirmed

- **[87] `MIMLYS_WORKER` is both covered and not covered**
  - Line: 30 (the environment row: "covered: the variables named in the list"), 56 (the list names `MIMLYS_WORKER`), 38 (the worker protocol row: "not covered … so is the marker `MIMLYS_WORKER`")
  - Says: the marker is in the covered list, and is also declared not covered.
  - True: the runtime sets it for its own worker only (`crates/mimlys-exec/src/worker.rs:1398`). Only two processes of one release ever see it, as the worker protocol row explains.
  - Correction: keep the worker protocol row's reading, and say it at 56 too: "`MIMLYS_WORKER` (a marker of this release's worker; not covered, like the worker protocol)". Or make line 30's cell name it as the exception.
  - Status: confirmed

- **[88] The probe record's row names no page that gives its fields**
  - Line: 37
  - Says: "[Configuration] (…), [External design §19.2] (`model probe`), [§19.4]"
  - True: the entry's fields are given only in the `model probe` JSON row of the command-line reference (`reference/cli.md:1626`). The file's shape is in `crates/mimlys/src/probe_results.rs:8-23`.
  - Correction: add `reference/storage.md` (once it has the shape, [26]) or the `model probe` row of `reference/cli.md` to the row's pages.
  - Status: confirmed

- **[89] "What a release reads" leaves out variables that the libraries read**
  - Line: 48 (proxies), and the list at 43-52
  - Says: "`HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY` (read by `interpreters install`)"
  - True:
    - `interpreters install` builds reqwest with its default proxy matcher (`crates/mimlys/src/download.rs:200-205`, no `no_proxy()`). That matcher also reads the lowercase `https_proxy`, `http_proxy`, `all_proxy` and `no_proxy`, and `REQUEST_METHOD`. When `REQUEST_METHOD` is set, the HTTP proxy variable is ignored. (Read in the pinned crates' sources: hyper-util 0.1.22, `src/client/proxy/matcher.rs:226-233`; reqwest 0.13.5, `src/proxy.rs:477-478`.)
    - The command-line parser (clap, with its default colour support) reads `NO_COLOR`, `CLICOLOR`, `CLICOLOR_FORCE`, `TERM`, `COLORTERM` and `CI` for its help and usage output (anstyle-query 1.1.6, `src/lib.rs:24-134`).
  - Correction:
    - Name the lowercase forms beside the uppercase ones, and say that `REQUEST_METHOD` makes `HTTP_PROXY` ignored.
    - Add a bullet for the colour variables the parser reads for help and usage errors.

    Whether those are covered by the contract follows the single coverage rule, which is written elsewhere. The page must at least name them.
  - Status: confirmed

## docs/src/maintainers/architecture.md

- **[90] The `mimlys` crate's dependencies leave out its HTTP client**
  - Line: 33
  - Says: "The other five crates, and a command-line parser"
  - True: `mimlys` also depends on an HTTP client, `reqwest` (`crates/mimlys/Cargo.toml:34`), which `interpreters install` uses (`crates/mimlys/src/download.rs:200`). Line 31 gives an HTTP client as what marks `mimlys-model`, so a reader looks only there.
  - Correction: "The other five crates, a command-line parser, and an HTTP client (for `interpreters install`)".
  - Status: confirmed

- **[91] "The worker is one child of the runtime process"**
  - Line: 45
  - Says: "The worker is one child of the runtime process, started at the first execution of a sandbox or a host tool"
  - True:
    - One worker at a time serves a runtime's executions (LIM-X2).
    - On macOS and Windows the worker belongs to one task, and is replaced at another task's first execution (external design §13).
    - The dependency step has a one-shot worker of its own.
    - `status` and the fitness probe start a probe worker.
  - Correction: say "one worker at a time", and name the other workers: the per-task worker of macOS and Windows, the dependency step's own worker, and the probe's worker. A pointer to external design §13 is enough.
  - Status: confirmed

- **[92] The daemon's registry record is called an entry**
  - Line: 56
  - Says: "It holds one entry for each execution slot taken (LIM-X5), each engine gate held (LIM-O12), each runtime that waits for either, and each daemon."
  - True: a daemon's record is a file of its own kind, `daemon-<id>.daemon`, and on purpose not an entry. An older release reaps an entry it cannot parse, so it leaves this record alone (`crates/mimlys/src/registry/daemon.rs:1-12`; external design §19.5).
  - Correction: "one entry for each slot, gate and waiting runtime, and, for a daemon, a record of its own kind (not an entry, so that an older release leaves it alone)".
  - Status: confirmed

- **[93] "Never exchanged between versions": `stop` is**
  - Line: 66
  - Says: "the requests after them are the runtime's own and are never exchanged between versions"
  - True: `stop` is read whatever the versions. On a refused connection the daemon still reads `Request::Stop` (`crates/mimlys/src/daemon/wire.rs:199-201`). External design §19.5 says "`stop` is also fixed for every version".
  - Correction: add the exception: "except `stop`, which is fixed for every version, so that any release can stop any release's daemon".
  - Status: confirmed

- **[94] "No filesystem access" before the last stage**
  - Line: 91
  - Says: "the twelve stages of external design §6.3; no filesystem access happens before the last."
  - True: the step measures the workspace's size for the quota before stage 1 (`crates/mimlys-core/src/runtime/loop_.rs:446`, `remaining_bytes`), and stage 10 compares against that size. What holds is REQ-DEC-007: no path that an argument names is touched before execution.
  - Correction: "no path that an argument names is touched before the last (the quota's measure of the workspace is taken before stage 1 and reads no argument)".
  - Status: confirmed

- **[95] "The only path into the user's tree is promotion"**
  - Line: 115
  - Says: "the only path into the user's tree is promotion."
  - True: two commands write to the project: `promote`, and `rollback --promotion`, which puts back what a promotion replaced. Each asks first (`crates/mimlys-core/src/runtime/control.rs:972`, `revert_promotion`). RFC 021 (What writes to your project) decided this wording, and external design line 44 already uses it.
  - Correction: "only two commands write into the user's tree, `promote` and `rollback --promotion`, and each asks first."
  - Status: confirmed

- **[96] The guard table leaves out two guards the gate runs**
  - Line: 175-184 (line 173 says Repository guards has one section for each)
  - Says: the table lists the guards.
  - True:
    - `scripts/check-license-files.sh` runs in the `rules` job (`.github/workflows/ci.yml:399-401`).
    - `scripts/check-skip-tier.sh` runs in the `check` job (`ci.yml:205-206`).
    - `docs/src/maintainers/repository-guards.md` has a section for each (`:99`, "The Linux full tier"; `:293`, "check-license-files.sh").
  - Correction: add two rows:
    - `scripts/check-skip-tier.sh`: REQ-PLAT-003, no Linux test skips on the tier;
    - `scripts/check-license-files.sh`: each crate carries the root's `LICENSE` and `NOTICE`, byte for byte.
  - Status: confirmed

## docs/src/maintainers/requirements.md

A requirement is the deciding page. Each item below changes its text only where an RFC, a handoff or the external design shows that the text was the slip, and says which.

- **[97] P2 and B8: two commands write the user's tree**
  - Line: 80 (P2), 136 (B8)
  - Says: P2: "nothing touches the user's tree except `promote`"; B8: "Materialization in; `promote` out".
  - True: as in [95] (RFC 021, What writes to your project; `external-design.md:44`).
  - Correction:
    - P2: "nothing touches the user's tree except `promote` and `rollback --promotion`, each confirmed by the user".
    - B8: "Materialization in; `promote` and `rollback --promotion` out".
  - Status: confirmed

- **[98] REQ-ARCH-004 names two adapter traits too few**
  - Line: 157
  - Says: "the *adapter SPI* (`ModelBackend`, `ToolProvider`, `WorkspaceProvider` with its reading half `WorkspaceRead`, and `Persistence` with its reading half `PersistenceRead`; …)"
  - True: the SPI also has `BackendDirectory` and `Admission` (`crates/mimlys-core/src/spi.rs:266`, `:372`). External design §3 lists both, and RFC 002 makes §3 the normative text.
  - Correction: name `ModelBackend` with `BackendDirectory`, and add `Admission`, as §3 does.
  - Status: confirmed

- **[99] REQ-DEC-006 puts enumerations and bounds before canonicalization**
  - Line: 297
  - Says: "Arguments shall be validated against the tool's input schema (unknown properties refused, types, enumerations, bounds), then canonicalized"
  - True:
    - Stage 5 checks only the shape: required parameters, no unknown properties, JSON types (`crates/mimlys-core/src/tool.rs:216-249`).
    - Enumeration membership, lengths and ranges are checked at stage 8, after authorization, as `invalid_argument` with `allowed`, `min` or `max` (`tool.rs:251-330`; `crates/mimlys-core/src/validate.rs:283-286`, `:326-328`).
    - That is RFC 002 decision 3's order ("argument schema → canonicalization → authorization → semantic bounds") and external design §6.3.
  - Correction: the shape (unknown properties refused, required ones present, types) is checked first, then the arguments are canonicalized; enumerations and bounds are checked after authorization (stage 8, `invalid_argument`).
  - Status: confirmed

- **[100] REQ-APR-001: a profile lists tools, not effects**
  - Line: 375
  - Says: "for every tool or effect the profile lists"
  - True: a profile has only `approval_tools` (`crates/mimlys-core/src/policy.rs:171`). RFC 003 decision 1 decides "wherever a profile lists a tool".
  - Correction: "for every tool the profile lists".
  - Status: confirmed

- **[101] REQ-APR-007: a grant at the card asks the same action again; the model is not asked**
  - Line: 405
  - Says: "or issue a grant and let the model re-propose."
  - True:
    - A grant withdraws the pending request and asks the same action again, under a new approval request and the new grant set. The model is not consulted (`crates/mimlys-core/src/runtime/control.rs:1783-1790`, with `rebind_pending_approval` at `:1896-1960`).
    - External design §10.4 and `docs/src/reference/cli.md:1305-1307` say so. RFC 003 decision 3 says only "or grant instead".
  - Correction: "or issue a grant: the same action is then asked again under the new grant set, as a new approval request (a grant is not a decision)."
  - Status: confirmed

- **[102] REQ-TOOL-001 names three resource profiles; there are four**
  - Line: 436
  - Says: "a resource profile (`builtin`, `sandbox`, `host`);"
  - True: `ResourceProfile` also has `external` (`crates/mimlys-core/src/tool.rs:16-27`), and every imported MCP tool has it (`crates/mimlys-mcp/src/import.rs:162`). RFC 009 added MCP tools.
  - Correction: "a resource profile (`builtin`, `sandbox`, `host`, or `external` for a tool of an MCP server);"
  - Status: confirmed

- **[103] REQ-TOOL-009's "only when" leaves out the retry after the worker died**
  - Line: 467
  - Says: "re-execute an action without consulting the model only when the failure cause is `tool_unavailable` or `timeout`, …"
  - True: an idempotent action whose first execution ended `sandbox_fault{worker_died}` is retried once (`crates/mimlys-core/src/action.rs:758-760`). External design §7.5 decided it ("retry once for `worker_died` when idempotent"). Both texts date from the first baseline.
  - Correction: add the third case: "or, once, `sandbox_fault{worker_died}` on its first execution, when the tool is idempotent (external design §7.5)".
  - Status: confirmed

- **[104] REQ-SBX-001 and REQ-SBX-010 read as if host tools did not exist**
  - Line: 480 (REQ-SBX-001), 512 (REQ-SBX-010)
  - Says: "Generated code shall run only inside Wasmtime in the worker"; "The runtime shall not invoke a host compiler on generated code."
  - True:
    - A declared host tool, such as `cargo test`, compiles and runs project code natively under the OS confinement, not in Wasmtime. That includes code the model wrote (`crates/mimlys-exec/src/host_tool.rs`; REQ-CONF-004, REQ-CONF-006; `docs/src/reference/host-tools.md:1-8`).
    - The design states the rule correctly: "Generated code runs only in the sandbox …; host tools only under confinement" (`external-design.md:49`).
    - RFC 005 came before host tools (RFC 011).
  - Correction:
    - REQ-SBX-001: the runtime itself runs generated code only in Wasmtime in the worker (`run_script`, `run_wasm`). Project code runs natively only through a host tool the administrator declared, under confinement at tier `full` (REQ-CONF-004, REQ-CONF-006).
    - REQ-SBX-010: the runtime itself never invokes a host compiler. A declared host tool may compile and run project code, under confinement (REQ-CONF-006).
  - Status: confirmed

- **[105] REQ-SBX-005: `output_truncated` "carries the total size"**
  - Line: 495
  - Says: "the notice `output_truncated` carries the total size."
  - True:
    - The sandbox stops a script at its first write past LIM-S4 (`crates/mimlys-exec/src/sandbox/wasi.rs:50-64`), so the total is never known. The worker sets both `total_bytes` and `captured_bytes` to the bytes kept (`crates/mimlys-exec/src/worker_main.rs:850-856`).
    - A host tool's notice carries the real total, because its reader drains the pipe (`crates/mimlys-exec/src/host_tool.rs:640-647`).
  - Correction: "… the notice `output_truncated` carries the bytes kept; for a script, which is stopped at the bound, `total_bytes` equals them (at least that many were written); for a host tool it is the whole stream's size."
  - Status: confirmed

- **[106] REQ-CONF-005: Windows "a restricted token", macOS "rlimits"**
  - Line: 543
  - Says: "Windows: … a restricted token. macOS: a Seatbelt profile, rlimits and a resident-size watchdog."
  - True:
    - Windows: where the system refuses the restricted token together with the container, the container's own lowbox token is used alone, and P reports `enforced (appcontainer)` (`crates/mimlys-exec/src/confine/windows.rs:1063-1065`; handoff 011b, "P is the container's token first"; external design §13.3).
    - macOS sets no rlimit (`crates/mimlys-exec/src/confine/macos.rs:873`, `rlimit_memory: false`). M is `rss_watchdog` and C is `process_count_watchdog` (`macos.rs:713-714`). RFC 011 point 7 settled that `RLIMIT_NPROC` is not used.
  - Correction:
    - Windows: "… a restricted low-integrity token with the container where the system accepts the pair, else the container's own token".
    - macOS: "a Seatbelt profile, a resident-size watchdog and a process-count watchdog".
  - Status: confirmed

- **[107] REQ-CONF-011: `data_directory` is not a word in any output**
  - Line: 579
  - Says: "(reason `data_directory`: a read path must not reach the tasks' trees or the store)"
  - True: the refusal is a sentence: "is / is inside / contains the data directory "<dir>" (REQ-CONF-011: a read path must not reach the tasks' trees or the store)". No reason word `data_directory` is written anywhere (`crates/mimlys-core/src/host_tool.rs:494-507`). No RFC or handoff names the word.
  - Correction: drop "reason `data_directory`", which reads as a word to match. Say that the refusal's message names the data directory and why ("a read path must not reach the tasks' trees or the store").
  - Status: confirmed

- **[108] REQ-CTX-003 states a hard bound with no exception**
  - Line: 694
  - Says: "The context shall not exceed LIM-C1, counted over everything sent …"
  - True: when the part that is never dropped already exceeds the budget on its own, the request is sent anyway, and the step records `over_budget` (`crates/mimlys-core/src/runtime/context.rs:325`). RFC 007 decision 3 decided exactly this, and external design §15.3 says it.
  - Correction: add "When what is never dropped alone exceeds LIM-C1, the request is sent anyway and the step records `over_budget` (RFC 007 decision 3)."
  - Status: confirmed

- **[109] REQ-CTX-005 does not cite LIM-I20 and LIM-I21**
  - Line: 706
  - Says: "One imported tool's rendering, and the values of one enumeration, shall be bounded at import …"
  - True: the bounds are LIM-I20 and LIM-I21 (`docs/src/maintainers/limits-and-defaults.md:67-68`).
  - Correction: "… bounded at import (LIM-I20, LIM-I21) …".
  - Status: as reported (the register's rows were read; the code was not re-read, since only a citation is added)

- **[110] REQ-CTX-006: `read_file`'s `start_line` is an argument, not a result**
  - Line: 712
  - Says: "(`read_file`'s `truncated` and `start_line`, a listing's `truncated`)"
  - True: `start_line` is an argument. The result reports its cut with `truncated`, `total_chars` and `line_range` (external design §11; `crates/mimlys-exec/src/builtin/read_file.rs`).
  - Correction: "(`read_file`'s `truncated` and `line_range`, a listing's `truncated`)".
  - Status: confirmed

- **[111] REQ-CTX-007: "LIM-W5 content shall be redacted"**
  - Line: 715
  - Says: "Configured secret values and LIM-W5 content shall be redacted from observations before they enter the context."
  - True:
    - The redactor takes configured secret values only (`crates/mimlys-core/src/context.rs:240`).
    - LIM-W5 paths are kept out of the workspace at materialization, and refused at stage 7 (`crates/mimlys-core/src/hooks.rs:57`).
    - RFC 007 decision 4: "LIM-W5 content already never enters the workspace". REQ-PRIV-002 states it correctly.
  - Correction: "Configured secret values shall be redacted from observations before they enter the context; LIM-W5 content never enters them, being excluded from the workspace and from reading (REQ-PRIV-002)."
  - Status: confirmed

- **[112] REQ-PERS-007 names two dispositions only**
  - Line: 778
  - Says: "reversible → the pre-execution snapshot is restored and the task halts with `recovered`; non-reversible → the task halts with `unknown_outcome` and lists the action."
  - True: the rule is external design §7.2's "After `unknown`" (`crates/mimlys-core/src/action.rs:793-805`; `crates/mimlys-core/src/recovery.rs:55-95`):
    - an action that changed nothing, or that may be run again (no effect, a read, an idempotent `external_read`), is clean: nothing is restored, and the task halts `recovered`;
    - a workspace write is rolled back to its pre-execution snapshot, `recovered`;
    - anything else (a host write, an `external_read` that is not idempotent, an `external_write`) halts `unknown_outcome`;
    - a task with no action in flight halts `recovered`.
  - Correction: "Its disposition follows external design §7.2: an action that changed nothing or may be run again, and a task with no action in flight → `recovered`; a workspace write → its pre-execution snapshot is restored, `recovered`; any other effect → `unknown_outcome`, listing the action."
  - Status: confirmed

- **[113] REQ-SCHED-001: a task a decision sets running waits in line as `running`**
  - Line: 826, 829
  - Says: "At most LIM-X1 tasks shall be `running` per runtime" and "A decision that sets a task running waits in line too … so that no path sets more than LIM-X1 tasks running."
  - True:
    - Under a daemon, a task that a decision set running behind the task holding the place waits in line, `running` in the store and marked as having no step, until its turn (`crates/mimlys-core/src/driver.rs:535-590`, `mark_stepless`; external design §19.5).
    - So `task list` can show two `running` tasks while only one runs.
    - LIM-X1 counts the tasks a step runs (`docs/src/maintainers/limits-and-defaults.md:109`; handoff 018b-12 item 2).
  - Correction: say that LIM-X1 counts the tasks a step runs. A task that a decision set running, or that a start's recovery set running, waits in line `running` in the store, with no step, until its turn, and is not counted.
  - Status: confirmed

- **[114] REQ-SCHED-006: the admission wait's words, and when entries are reaped**
  - Line: 847-848
  - Says: "its view saying `waiting: admission (…)`"; "a stale entry is reaped at every open"
  - True:
    - The view says `waiting for a free slot: N of N (admission_slots) taken by runtimes <pids>` (`crates/mimlys/src/messages.rs:1687-1697`).
    - Every take reaps first, under the registry's lock, and so does `runtime reap`. A reader (`status`, `task show`) lists entries and removes none (`crates/mimlys/src/registry.rs:15-17`, `:778-801`).
    - External design §19.3 and the threat register's note at line 93 say "at every take".
  - Correction: quote the program's words ("`waiting for a free slot: … (admission_slots) taken by runtimes <pids>`"). Say "a stale entry is reaped at every take, and by `mimlys runtime reap`; a reader removes none".
  - Status: confirmed

- **[115] REQ-SCHED-007: the task's deadline ends the wait at the gate**
  - Line: 853
  - Says: "the wait is a metric and a log line and is bounded by the request's own deadline."
  - True:
    - The task's deadline ends the wait (`EngineGate::DeadlinePassed`, halt `budget_deadline`).
    - The request's own deadline (LIM-M1) starts only after the gate is entered (`crates/mimlys-core/src/runtime/loop_.rs:708-728`).
    - External design §19.3 and RFC 013 decision 7 ("starts when the request is sent, not when it waits") agree.
  - Correction: "the wait is a metric and a log line; the first stop request and the task's deadline end it (the task then halts `budget_deadline`), and the request's own deadline (LIM-M1) starts when the request is sent."
  - Status: confirmed

- **[116] REQ-OBS-005: `task prune --audit` removes audits too**
  - Line: 880
  - Says: "Events are retained until the user removes a task's audit with `task delete --audit`; no timer"
  - True: `task prune --audit` removes the audits of the tasks it deletes (`crates/mimlys/src/commands/prune.rs:270-280`, `:314`, `:438`; `docs/src/reference/cli.md:752`).
  - Correction: "with `task delete --audit` or `task prune --audit`".
  - Status: confirmed

- **[117] REQ-SEC-015: the rollback of a promotion writes the project too**
  - Line: 967
  - Says: "Nothing but `promote_workspace` shall write to the project scope."
  - True: `rollback --promotion` writes the project to put back what a promotion replaced (`crates/mimlys-core/src/runtime/control.rs:972`, `revert_promotion`; `crates/mimlys/src/commands/rollback.rs:31`). RFC 006 decision 5 decided the reversal, INV-10 admits it, and RFC 021 says "Two commands write to your project".
  - Correction: "Nothing but promotion and the rollback of a promotion (which puts back what that promotion replaced), each a command of the user, shall write to the project scope."
  - Status: confirmed

- **[118] REQ-PRIV-001: "Only the workspace and granted host paths"**
  - Line: 986
  - Says: "Only the workspace and granted host paths can enter observations"
  - True: since RFC 009, a granted MCP tool's result (web fetch and search; `crates/mimlys-mcp/src/tools.rs`, `map_outcome`) enters observations, and so does a host tool's output. External design §8 classes `payload` as external data.
  - Correction: "Only the workspace, granted host paths and the results of tools the task was granted (external tools, host tools) can enter observations; …"
  - Status: confirmed

- **[119] REQ-PRIV-005 leaves out the downloads**
  - Line: 1004
  - Says: "The documentation shall state what leaves the host: prompts to the backend (and whether it is local), tool arguments to external servers, and nothing else."
  - True: `interpreters install`, and `init` when it installs the interpreter, download the pinned module, and name its address before they start (`crates/mimlys/src/commands/interpreters.rs:60`, `:98-99`; `crates/mimlys/src/commands/init.rs:289`, `:539-544`). The page for users already says so (`docs/src/what-mimlys-may-do.md:48`).
  - Correction: add to the list the download that `init` or `interpreters install` names before it starts. The dependency step's network belongs in the same sentence; it is written elsewhere, so leave that part to it.
  - Status: confirmed

- **[120] REQ-MCP-005: the runtime never reads a redirect**
  - Line: 1095
  - Says: "validated against the task's `network` grants … before the call and again on a `redirected` result"
  - True: no code reads a `redirected` result's location. The result goes to the model as a tool error. The model may propose a call to the new address, and stage 7 validates that call like any other (RFC 009 decision 5; external design §11.1).
  - Correction: "validated … before every call, including the call the model proposes after a `redirected` result; the runtime never follows or reads a redirect itself."
  - Status: confirmed

- **[121] REQ-MCP-005: rypsok reads `http` over `https` "by default"**
  - Line: 1099
  - Says: "(rypsok reads an `http` URL over `https` in any case)"
  - True: the source (handoff 009d) says "by default". The rule holds without the claim, because the scheme is judged first (`crates/mimlys-core/src/grant.rs:303-305`, `:318-320`).
  - Correction: "by default" in place of "in any case", or drop the parenthesis.
  - Status: confirmed

- **[122] REQ-CLI-001: `SIGABRT` holds on Linux and macOS**
  - Line: 1159
  - Says: "an ending held up for five seconds, which is aborted, so that the process ends by `SIGABRT`."
  - True: as in [86] (`crates/mimlys-exec/src/panic_hook.rs:156`).
  - Correction: "which is aborted (by `SIGABRT` on Linux and macOS), so the code is not 101."
  - Status: confirmed

- **[123] REQ-CLI-010: errors a person can fix carry other kinds too**
  - Line: 1205
  - Says: "Every error a person can fix shall carry the kind `invalid_request` or `unavailable`, never `internal`"
  - True:
    - External design §18 gives errors a person can fix other kinds too: `denied` with `untrusted_place` (`crates/mimlys/src/app.rs:339`, `:427`, `:706`), `conflict` with `holder_pid`, and `not_found`.
    - RFC 018's decision says: a setting to give or fix is `invalid_request`; a backend, engine or download that does not answer is `unavailable`; `internal` is a defect and nothing else.
  - Correction: "Every error a person can fix shall carry a kind other than `internal` (external design §18): a setting to give or fix is `invalid_request`, a component that does not answer is `unavailable`."
  - Status: confirmed

- **[124] REQ-MAIN-006 does not state the writers' refusal**
  - Line: 1369-1372
  - Says: the rule for readers only.
  - True: a command that changes or runs a task refuses a task that holds a newer release's word. The kind is `state`, and the refusal names the record, the field and the word. `task prune` leaves such a task, and recovery at a start leaves it as it is (external design §22; handoff 004e item 2; `crates/mimlys/tests/newer_writers.rs:1-20`).
  - Correction: add one sentence: "A command that changes or runs a task shall refuse a task whose records hold such a word (kind `state`, naming the record, the field and the word); `task prune` and recovery leave it as it is."
  - Status: confirmed

## docs/src/maintainers/external-design.md

- **[125] §3 cites the wrong requirement for the snapshot store**
  - Line: 85
  - Says: "`WorkspaceProvider` with `WorkspaceRead` (the snapshot store of REQ-ARCH-004, …)"
  - True: REQ-ARCH-004 names no snapshot store. REQ-ARCH-001 does: "`mimlys-persist` (SQLite store and snapshot store)" (`requirements.md:144`).
  - Correction: cite REQ-ARCH-001.
  - Status: confirmed

- **[126] §4 and §19.5: a client can say that it does not know whether a request took effect**
  - Line: 201 (§4), 1722-1723 (§19.5)
  - Says: 201: "A client never tells the user that it does not know whether a request took effect."; 1722-1723: "A broken connection: the client reconnects within LIM-O14 and sends the same request once more … It never says that it does not know whether a request took effect."
  - True:
    - When a daemon can be reached again, the client sends the request again under its own id, and answers with what the store recorded.
    - When no daemon answers, the command fails `unavailable` with reason `not_sent` or `answer_lost`. `answer_lost` says the request may have taken effect, and which command shows whether it did (`crates/mimlys/src/client.rs:130-147`; `crates/mimlys/src/messages/daemon.rs:523-528`; `crates/mimlys/src/daemon/transport.rs:11-15`).
    - §19.5 itself says so at 1662-1663.
  - Correction: at both places, make the sentence conditional. When the repeat is answered, the client answers with what the store recorded. When no daemon answers, the command fails as "What a command says when the daemon goes away under it" says: `not_sent`, or `answer_lost`, which says the request may have taken effect and which command shows whether it did.
  - Status: confirmed

- **[127] §5.1: which recovered tasks `auto_resume` sets running**
  - Line: 237
  - Says: "`recovery.auto_resume`, a clean disposition, and a daemon's start"
  - True: under `auto_resume`, a daemon's start sets running a task whose disposition is `clean` (no action in flight, or a read action). It also sets running one that is `rolled_back`, when its snapshot was restored. It never sets running an `unknown_outcome` task (`crates/mimlys-core/src/recovery.rs:55-90`). §16.3 (1129, "a restored or empty disposition") already says this.
  - Correction: "a disposition that restored the snapshot or needed nothing restored (`clean` or `rolled_back`)", as §16.3 does. "A clean disposition" reads as the event's word `clean` alone.
  - Status: confirmed

- **[128] §5.1: a pause during a step is not a visible flag until the step ends**
  - Line: 255
  - Says: "A pause requested during a step is a visible `pause_requested` flag until the boundary."
  - True: while a step is in flight, a pause is noted in memory (`crates/mimlys-core/src/runtime/steps.rs:248-250`). It is written when the step ends (`steps.rs:330-357`, whose comment states the design). So `task show` from another process does not see it during the step. Line 166 ("noted at once and taken at the next boundary") is right.
  - Correction: "A pause requested during a step is noted at once and written as the `pause_requested` flag when the step ends; until then another process does not see it."
  - Status: confirmed

- **[129] §6 says nothing of the `tool_calls` transport**
  - Line: 294 (§6.2), 354 (the hints)
  - Says: "The model returns exactly one JSON object."; "Hints … come from a fixed table".
  - True:
    - In the `tool_calls` transport, the reply's one call is first mapped to this object (`crates/mimlys-core/src/native.rs:299-330`).
    - Each of these becomes a reply with no decision, rejected `malformed`: no call, several calls, an unknown function, arguments that are not one object, or a reserved function carrying `decision` (`crates/mimlys-model/src/openai.rs:1316-1324`).
    - The hints of `malformed` and `unknown_tool` differ by transport (`crates/mimlys-core/src/rejection.rs:86-100`, `hint_for`).
    - A native `act` carries no `reason` (`native.rs:316`), so its card has no "Model's stated reason" line.
  - Correction:
    - In §6.2, add one sentence: in the `tool_calls` transport the reply's single call is first mapped to this object (REQ-DEC-003, §15.4), and every failure of that mapping is `malformed`; a native `act` has no `reason`.
    - In the hint sentence: "a fixed table per transport: `malformed` and `unknown_tool` read differently in the `tool_calls` transport".
  - Status: confirmed

- **[130] §6.3 stage 8 does not name enumerations or lengths**
  - Line: 329
  - Says: "| 8 | Semantic bounds: numeric ranges, pattern validity, size of `content` ≤ LIM-W3 | `invalid_argument` |"
  - True: stage 8 also checks an argument's enumeration membership and string lengths (`crates/mimlys-core/src/tool.rs:251-330`, "Stage 8: bounds — lengths, ranges, enumeration membership"). See also [99].
  - Correction: "Semantic bounds: enumeration membership, string lengths, numeric ranges, pattern validity, size of `content` ≤ LIM-W3".
  - Status: confirmed

- **[131] §6.3 does not say where `denied{arguments_do_not_fit}` is decided**
  - Line: 331 (stage 11)
  - Says: "| 11 | Approval or question: the task waits; a rejection yields `approval_rejected` | `approval_rejected` |"
  - True: after the validator authorizes an action that needs approval, the loop builds the card. When the card cannot name every argument within LIM-I6, the decision is refused there, `denied{arguments_do_not_fit}`, before it is recorded (`crates/mimlys-core/src/runtime/loop_.rs:942-962`). So a decision that is also over budget is refused `budget` (stage 10) first.
  - Correction: in stage 11's row, say that an action whose card cannot name every argument within LIM-I6 is refused `denied` (`arguments_do_not_fit`) at this stage, before the task waits.
  - Status: confirmed

- **[132] "No filesystem access happens before stage 12"**
  - Line: 336
  - Says: "No filesystem access happens before stage 12."
  - True: as in [94] (`crates/mimlys-core/src/runtime/loop_.rs:446`).
  - Correction: "No path that an argument names is touched before stage 12 (the workspace's size for the quota is measured before stage 1 and reads no argument)."
  - Status: confirmed

- **[133] §6.4's `schema` row says "bad enumeration" without saying whose**
  - Line: 345
  - Says: "| `schema` | Missing or unknown field, wrong type, bad enumeration | …"
  - True: a bad enumeration value is `schema` only in the decision's own fields (stage 3). In a tool's argument it is `invalid_argument` with `allowed` (stage 8; `crates/mimlys-core/src/validate.rs:326-328`).
  - Correction: "bad enumeration in a decision field (in a tool argument it is `invalid_argument`)".
  - Status: confirmed

- **[134] §6.4: `completion_check_running` is listed as a live `state` reason**
  - Line: 349
  - Says: "`reason` from `not_running`, `pending_user_item`, `completion_check_running`, `plan_required` …"
  - True: the reason exists (`crates/mimlys-core/src/rejection.rs:207`, `:266`), but no code produces it. The completion check runs inside the step. The same table marks another word as "(covered; no stage of this release produces it)".
  - Correction: add the same mark after `completion_check_running`. (See [11] for the page for users.)
  - Status: confirmed

- **[135] §7.1: the action lifecycle leaves out the retry edge**
  - Line: 376-381 (the diagram; 379 is the `authorized ──▶ running` line)
  - Says: `failed{cause}` as an end.
  - True: a runtime retry re-arms a failed action, `failed` → `authorized`, while the executions are below LIM-T3 (`crates/mimlys-core/src/action.rs:417-432`, `rearm_for_retry`). §7.5 relies on it.
  - Correction: add the edge `failed ──▶ authorized` (a runtime retry, §7.5, while executions < LIM-T3).
  - Status: confirmed

- **[136] §7.4: a host tool never ends `output_limit`**
  - Line: 423
  - Says: "| `output_limit` | LIM-S4 or LIM-H4 reached | absent |"
  - True: when a host tool's stream goes past LIM-H4, the stream is cut and the tool keeps running. The cut is reported with `output_truncated{captured_bytes}` (`crates/mimlys-exec/src/host_tool.rs:598-648`), as lines 480 and 841 of this page say.
  - Correction: "| `output_limit` | LIM-S4 reached (a host tool's output past LIM-H4 is cut, not ended) | absent |"
  - Status: confirmed

- **[137] §7.5: a workspace quota breach does not arrive as `resource_exhausted`**
  - Line: 434
  - Says: "`resource_exhausted{limit}` | … workspace quota | feedback; workspace quota halts"
  - True:
    - No execution returns `ResourceLimit::Workspace`. It is only matched (`crates/mimlys-core/src/action.rs:752-756`).
    - A built-in write over the quota is rejected `budget{workspace}` at stage 10 (`crates/mimlys-core/src/hooks.rs:192-211`).
    - An execution that grows the tree past LIM-W1 succeeds and keeps its writes. The task then halts `workspace_quota` at the step boundary (`crates/mimlys-core/src/runtime/loop_.rs:2597-2602`).
  - Correction: drop "workspace quota" from this row. Beside the table, say that the quota is met as a `budget{workspace}` rejection at stage 10 (built-in writes), or as the halt `workspace_quota` at the boundary (an execution's writes are kept).
  - Status: confirmed

- **[138] §8: what `output_truncated`'s `total_bytes` means for a script**
  - Line: 480
  - Says: "`output_truncated{stream, total_bytes, captured_bytes?, copy_cut?}`" (no meaning given for `total_bytes`)
  - True: as in [105] (`crates/mimlys-exec/src/worker_main.rs:850-856`; `crates/mimlys-exec/src/host_tool.rs:640-647`).
  - Correction: add: "for a script's stream past LIM-S4, the program is stopped at the bound, so `total_bytes` equals `captured_bytes`; a host tool's carries the stream's whole size."
  - Status: confirmed

- **[139] §8: `stopped_before_start` also follows a deadline**
  - Line: 483
  - Says: "`stopped_before_start` (… a stop signal came after the action's step had begun and before the action began …)"
  - True: it is also written when the task's deadline passes while the action waits for an execution slot. The task then halts `budget_deadline` (`crates/mimlys-core/src/runtime/loop_.rs:1897-1902`; the notice's doc comment, `crates/mimlys-core/src/observation.rs:102-105`).
  - Correction: add "or the task's deadline passed while the action waited for an execution slot (the task then halts `budget_deadline`)".
  - Status: confirmed

- **[140] §8: "Only the workspace and the granted host paths can enter an observation"**
  - Line: 486
  - Says: as quoted.
  - True: as in [118].
  - Correction: name the results of granted tools too (external tools, host tools).
  - Status: confirmed

- **[141] §9: no grant expires in this release**
  - Line: 504, 525
  - Says: "`status` (`active`, `revoked`, `expired`), `valid_until?`"; "`active → revoked | expired`".
  - True: every grant is issued with `valid_until: None` (`crates/mimlys-core/src/runtime/control.rs:619-626`, `:1759-1766`). No request carries a `valid_until`, so no grant expires.
  - Correction: say that no request of this release sets `valid_until`, so `expired` is a covered word that no grant reaches.
  - Status: confirmed

- **[142] §10.1: the card's example shows a sentence the runtime cannot write**
  - Line: 539
  - Says: "Will         delete 3 files under the workspace"
  - True: the sentence for `delete_path` is `delete "<path>" from the workspace` (`crates/mimlys-core/src/approval.rs:207`). The card never looks at the tree.
  - Correction: `Will         delete "build" from the workspace`.
  - Status: confirmed

- **[143] §10.1 and §10.4: what counts as a used grant when it is revoked**
  - Line: 574 (§10.1), 584 (§10.4)
  - Says: 574: "Invalidation happens when … a used grant is revoked, …"; 584: "a grant from another terminal, or a revoke of a grant the action did not use, asks the request again under a new `approval_id`"
  - True: a revoked `tool` grant counts as used only when the pending action is of that tool. A revoked grant of any other kind (`network`, `host_tool`, …) always counts as used, failing closed, and the pending action is rejected `denied` (`crates/mimlys-core/src/runtime/control.rs:1877-1891`, `:1925-1955`). See [52].
  - Correction:
    - At 574, say what "used" means: a tool grant, when the action is of that tool; every grant of another kind, since it may have authorized the action's paths or destinations.
    - At 584: "or a revoke of a tool grant for another tool, asks the request again …". Say that revoking a grant of any other kind rejects the pending action `denied`.
  - Status: confirmed

- **[144] §11 and §13: three rules that the reference states and the design does not**
  - Line: 612-626 (§11), 840-842 (§13.3), and §13.3's Windows part
  - Says: nothing on these.
  - True:
    - (1) The built-in file tools look before they open, open without blocking, and refuse what is not a regular file (`not_a_file`, `is_directory`) (`crates/mimlys-exec/src/builtin/open.rs`).
    - (2) A host tool's standard input is closed on every platform (`crates/mimlys-exec/src/host_tool.rs:387`, `:447-448`).
    - (3) On Windows `cargo test` cannot be a host tool, because a container cannot open `NUL` (`docs/src/reference/host-tools.md:833-843`, measured).
  - Correction: add one line for each, in §11 for (1) and in §13.3 for (2) and (3), stating the rule as the reference does.
  - Status: as reported for (1) and (3) (the reference's statements; the code of (1) was not re-read here); confirmed for (2)

- **[145] §11: `read_file`'s default size, and its refusal over LIM-W3**
  - Line: 615
  - Says: nothing about a default `max_chars`, or about a file that is too large.
  - True: `max_chars` defaults to LIM-C2's head plus tail (`crates/mimlys-exec/src/builtin/read_file.rs:48-53`). A file over LIM-W3 is refused `tool_error{too_large}`, with `max_bytes` (`read_file.rs:57-69`).
  - Correction: add "`max_chars` defaults to LIM-C2 (head plus tail); a file over LIM-W3 is refused `tool_error{too_large}` with `max_bytes`".
  - Status: confirmed

- **[146] §11: `delete_path`'s two refusals**
  - Line: 620
  - Says: "| `delete_path` | `path`, `recursive?` | `deleted` | `workspace_write` |"
  - True: as in [75] (`crates/mimlys-exec/src/builtin/delete_path.rs:25-41`).
  - Correction: add to the row: "(the root is refused, `is_root`; a directory that is not empty needs `recursive`, else `not_empty`)".
  - Status: confirmed

- **[147] §11.1: the restart-counting bullet ends with a rule the code does not have**
  - Line: 639
  - Says: "a start it attempts that fails makes no later start a restart; a start that succeeds, for anyone, does."
  - True: whether a start counts for a task depends only on whether it is that task's first need of the server (`crates/mimlys-mcp/src/server.rs:446-480`; `first_need_of` at `:511-523`). What a listing or another task did before changes nothing. The bullet just above (636-637: "a task's first need of the server is free", "a start made for no task never counts for any task") says the same, so the last clause contradicts it.
  - Correction: replace the clause with "whether a start counts for a task depends only on whether it is that task's first need of the server; what a listing or another task did before changes nothing."
  - Status: confirmed

- **[148] §11.1: the SDK's listing cache is off**
  - Line: 643-651 (import at task creation)
  - Says: nothing.
  - True: the client turns off the SDK's `tools/list` response cache. So a failed listing is `unavailable` with its reason, and never an old list to pin (`crates/mimlys-mcp/src/client.rs:282-290`). THR-25 rests on this.
  - Correction: add one sentence: "Every listing asks the server: the SDK's response cache is off, so a failed listing is `unavailable`, never an earlier list (THR-25)."
  - Status: confirmed

- **[149] §11.1: what an input schema and an output schema may use**
  - Line: 644-645
  - Says: "the input schema converted to the flat parameter model …, the output schema kept whole for validation"
  - True: as in [81] (`crates/mimlys-mcp/src/import.rs:314-326`; `crates/mimlys-core/src/schema.rs:502-515`, `:644-646`).
  - Correction: name both subsets in these lines.
  - Status: confirmed

- **[150] §11.1: the listing's reasons are not complete**
  - Line: 650
  - Says: "its reasons … are `list:timeout`, `list:cancelled`, `list:too_many_pages`, `list:too_many_tools`, `startup_timeout` and `startup_cancelled`."
  - True:
    - An SDK error gives `list:<kind>`, where the kind is `protocol`, `transport`, `closed`, `response_shape`, `cancelled`, `timeout` or `other` (`crates/mimlys-mcp/src/client.rs:447`; `kind_of` at `:593-603`).
    - `status` and the payload also show `restart_limit_reached`, or `restart_limit_reached (last: …)` (`crates/mimlys-mcp/src/server.rs:184-193`), and `shutting_down` (`server.rs:492`).
  - Correction: list them all. Or say "among them", and name the `list:<kind>` family, `restart_limit_reached` and `shutting_down`.
  - Status: confirmed

- **[151] §12: "the binary carries each shipped build's artifact"**
  - Line: 712
  - Says: "the binary carries each shipped build's artifact and hash"
  - True: the binary carries the artifact's URL and SHA-256 (`crates/mimlys-exec/src/interpreters.rs:22-35`). `interpreters install` downloads the artifact, as line 716 says.
  - Correction: "the binary carries each shipped build's URL and SHA-256".
  - Status: confirmed

- **[152] §13.1: "One worker process per runtime"**
  - Line: 727
  - Says: "One worker process per runtime, spawned through the confinement interface at the first execution"
  - True: as in [91]. One worker at a time serves a runtime's executions (LIM-X2). On macOS and Windows the worker belongs to one task and is replaced at another task's first execution (785, 788). The dependency step has a one-shot worker of its own (861). `status` and the fitness probe start a probe worker (815, 847).
  - Correction: say that one worker at a time serves the runtime's executions, and name the others: the per-task worker of macOS and Windows, the dependency step's own worker, and the probe's worker.
  - Status: confirmed

- **[153] §13.2, §13.3 and §14.1: the write set also holds `/dev/null` on Unix**
  - Line: 743 (clause F: "the worker: the workspaces and temp"), 753 ("the write set: the workspaces and the temporary directory"), 892 ("which is the write set with `workspaces/`")
  - Says: the worker's write set is the workspaces and the temporary directory.
  - True: on Unix the worker's write set also holds `/dev/null` (`crates/mimlys/src/app.rs:560-563`).
  - Correction: add "and, on Unix, `/dev/null`" where the write set is listed (743, 753). At 892, say the write set is `tmp/` and `workspaces/`, and `/dev/null` on Unix.
  - Status: confirmed

- **[154] §13.3: F's Linux primitive is not called `landlock`**
  - Line: 758 (the Linux row, column F: "abstract Unix sockets scoped where the ABI allows (`landlock`)")
  - Says: F's primitive is `landlock`.
  - True: when F is enforced on Linux, the primitive reported is `landlock_resolve_unix` or `landlock+seccomp_no_unix_socket`, never `landlock` (`crates/mimlys-exec/src/confine/linux.rs:178-187`). Line 779 of this section already says so.
  - Correction: in the cell, name the primitive as line 779 does: `landlock_resolve_unix`, or `landlock+seccomp_no_unix_socket` below ABI 9. Change only the primitive's name. The rest of that cell (Landlock on older kernels) is written elsewhere.
  - Status: confirmed

- **[155] §13.5: `data_directory` is not a reason word**
  - Line: 864
  - Says: "(`data_directory`: each path compared by …)"
  - True: as in [107] (`crates/mimlys-core/src/host_tool.rs:494-507`).
  - Correction: describe the refusal as a message that names the data directory, not as a reason word.
  - Status: confirmed

- **[156] §14.1: "and so is every directory below it that mimlys makes"**
  - Line: 889
  - Says: "The data directory is owner-only (mode 0700; an owner-only DACL on Windows), and so is every directory below it that mimlys makes."
  - True:
    - The top-level directories (`workspaces`, `tmp`, `interpreters`) are made owner-only (`crates/mimlys/src/app.rs:866-881`, `create_private_subdir`).
    - These are made with the process's umask, typically 0755: `workspaces/<task_id>` with its `tree` and `tmp` (`crates/mimlys/src/workspace.rs:632-633`), the directories copied into a tree (`workspace.rs:372`), and each execution's `exec-*` directory (`crates/mimlys-exec/src/worker_main.rs:682`).
    - They stay private because the data directory itself is 0700. REQ-WS-001 and REQ-SEC-008 hold through it. On Windows the DACL is inherited.
  - Correction: "The data directory is owner-only (…). The directories mimlys makes directly in it are owner-only too; a task's own directories keep the process's umask on Unix and are reachable only through them."
  - Status: confirmed

- **[157] §15.1: where `feedback kind="tool_unavailable"` goes**
  - Line: 995-1007 (§15.1's table)
  - Says: nine segments. The `tool_unavailable` feedback is named (1039) but not placed.
  - True: it comes after the recent steps and the latest observation, before the decision request (segment 9). In the `tool_calls` transport it comes last (`crates/mimlys-core/src/runtime/context.rs:207-239`, `:279`).
  - Correction: add a line: "When a tool was unpinned or is unavailable, a `feedback kind="tool_unavailable"` segment comes after segment 8 and before segment 9 (last, in the `tool_calls` transport)."
  - Status: confirmed

- **[158] §16.2: the creation's transaction leaves out `workspace.snapshot`**
  - Line: 1114
  - Says: "One transaction commits the task's row, its grants, `task.created`, `workspace.materialized`, `tool.pinned`, the workspace's state (`active`) and the row of the snapshot it starts from"
  - True: the same transaction also writes `workspace.snapshot{reason: base | fork}` (`crates/mimlys-core/src/runtime/control.rs:684-692`; written in one transaction by `crates/mimlys-persist/src/store.rs:820-845`). The MCP servers' `server.started` events are written before it, outside it (`control.rs:663-666`).
  - Correction: add `workspace.snapshot` (reason `base`, or `fork` for a fork) to the list. Say that the servers' `server.started` events are written before the transaction, not in it.
  - Status: confirmed

- **[159] §16.3: a read action found running has no branch**
  - Line: 1122-1126 (the recovery diagram)
  - Says: branches for a reversible write, for an effect that cannot be undone, and for "no action in flight" only.
  - True: an action whose effect is `none`, `workspace_read`, `host_read` or an idempotent `external_read` can be run again. It is marked `unknown`, nothing is restored, the disposition is `clean`, and the task halts `recovered`, or runs again under `auto_resume` at a daemon's start (`crates/mimlys-core/src/action.rs:794-806`; `crates/mimlys-core/src/recovery.rs:68-73`).
  - Correction: add a branch: "effect can be run again (`none`, `workspace_read`, `host_read`, idempotent `external_read`) → nothing restored → halted(recovered), disposition `clean`". The diagram's order (the integrity check after recovery) is being rewritten elsewhere; give this branch to that rewrite.
  - Status: confirmed

- **[160] §16.4: "everything on disk belongs to one task"**
  - Line: 1144
  - Says: "No timer and no collector: everything on disk belongs to one task"
  - True: snapshot objects are "shared across snapshots and tasks" (890). A deletion removes "the objects no remaining manifest references" (976). So a shared object is freed by its reference count, with the last task that names it. RFC 006 decision 6 says the same in its own parenthesis ("through a reference count …, the objects its manifests use").
  - Correction: "No timer and no collector: what a task holds goes with its `task delete`; an object shared with other tasks goes with the last task that references it (§14.6)."
  - Status: confirmed (the pages and RFC 006 read against each other)

- **[161] §17.1: fields and words that `events --json` carries and the page does not name**
  - Line: 1162 (`task.recovered{disposition}`), 1173 (approvals), 1176 (questions), 1177 (grants), 1179-1180 (`workspace.snapshot{reason}`, `workspace.rollback`), 1188 (`tool.pinned`, `tool.unpinned`). Line 1985 promises that every fixed word is documented.
  - Says: `task.recovered{disposition}` with no words; `approval.requested`, `approval.decided{decision}`, `approval.invalidated`; `question.*`; `grant.issued`, `grant.revoked`; `workspace.rollback`; `tool.pinned`, `tool.unpinned`, with no fields.
  - True (`crates/mimlys-core/src/event.rs`):
    - `task.recovered{disposition}`: `clean`, `rolled_back` or `unknown_outcome` (`:48-58`, `:446-449`);
    - `approval.requested{approval_id}`; `approval.decided{approval_id, decision}`, with `decision` one of `approved`, `rejected` or `expired` (`:36-46`); `approval.invalidated{approval_id}` (`:306-337`);
    - `question.asked`, `question.answered` and `question.withdrawn`, each `{question_id}` (`:355-370`);
    - `grant.issued` and `grant.revoked`, each `{grant_id}` (`:374-382`);
    - `workspace.snapshot{snapshot_id, reason}` and `workspace.rollback{snapshot_id}` (`:389-401`);
    - `tool.pinned{tool, hash}` and `tool.unpinned{tool}` (`:452-462`).
  - Correction: give each of these events its fields, and give `disposition` and `decision` their three words each, in §17.1 itself.
  - Status: confirmed

- **[162] §19.2: `SIGABRT` holds on Linux and macOS**
  - Line: 1371
  - Says: "an ending held up for five seconds is aborted, so the process ends by `SIGABRT` instead of 101"
  - True: as in [86] (`crates/mimlys-exec/src/panic_hook.rs:156`).
  - Correction: "is aborted (by `SIGABRT` on Linux and macOS) instead of ending with 101".
  - Status: confirmed

- **[163] §19.6: `init --engine` alone, without a terminal, is refused**
  - Line: 1817-1818
  - Says: "**with `--engine` alone:** no download and no probe;"
  - True:
    - With an engine, no `--model` and no `--yes`, `init` is refused (`init_needs_model_or_yes`).
    - With `--engine` and `--model` and no `--yes`, it writes the file, with no look, no download and no probe (`crates/mimlys/src/commands/init.rs:421-430`).

    See [44].
  - Correction: "**with `--engine` and `--model`, no `--yes`:** no look, no download and no probe; **with `--engine` and neither `--model` nor `--yes`:** refused, saying to name the model or add `--yes`".
  - Status: confirmed

## docs/src/maintainers/limits-and-defaults.md

- **[164] LIM-U4: the range of an instant**
  - Line: 25
  - Says: "| LIM-U4 | Timestamps in records and output | RFC 3339, UTC, millisecond precision |"
  - True: an instant outside `INSTANT_MIN_MILLIS` to `INSTANT_MAX_MILLIS` (the years −9999 to 9999, the range 0.16.0 accepts) is refused (`crates/mimlys-core/src/clock.rs:24-45`).
  - Correction: add "within the years −9999 to 9999 (`clock.rs`'s bounds); an instant outside is refused".
  - Status: confirmed

- **[165] Two defaults have no row**
  - Line: the tables (LIM-T1 at 33; the LIM-M family)
  - Says: no row for the ceiling's `max_steps` default (200), or for a backend's `temperature` (0.0).
  - True:
    - `[policy.ceiling] max_steps` defaults to 200, range 1–1000 (`crates/mimlys-core/src/policy.rs:312`, `LIM_T1_STEPS_RANGE.1.min(200)`).
    - `temperature` defaults to 0.0, range 0.0–2.0 (`crates/mimlys/src/config.rs:733-735`; `crates/mimlys/src/backends.rs:140`).
    - REQ-CFG-002 says every default is the register's.
  - Correction: add two rows, each with the next free id in its family (grep the register for the id first):
    - the ceiling's step budget: 200, range 1–1000, key `[policy.ceiling] max_steps`;
    - the sampling temperature: 0.0, range 0.0–2.0, key `[backends.<name>] temperature`.

    Then point `configuration.md` at them ([68]).
  - Status: confirmed

- **[166] LIM-C2: "the most `read_file` returns at once"**
  - Line: 76
  - Says: "also the most `read_file` returns at once (`max_chars`)"
  - True: LIM-C2 is `read_file`'s default `max_chars` (`crates/mimlys-exec/src/builtin/read_file.rs:48-53`). The most it returns is LIM-I19; the row's own default column says "`max_chars` at most LIM-I19".
  - Correction: "also `read_file`'s default `max_chars` (at most LIM-I19)".
  - Status: confirmed

- **[167] LIM-O23 bounds two more waits**
  - Line: 159
  - Says: "Wait of `mimlys daemon start` for the daemon it started to answer a hello"
  - True: the same value also bounds two other waits:
    - an on-demand start's wait for a store that another process holds (`crates/mimlys/src/daemon/command.rs:661-670`);
    - `daemon stop`'s wait for a store that is still held (`command.rs:1095-1104`).
  - Correction: "Wait of `daemon start` for its daemon's hello; also an on-demand start's wait for another holder of the store, and `daemon stop`'s wait for the store to be let go".
  - Status: confirmed

## docs/src/maintainers/threat-register.md

- **[168] THR-23 cites REQ-SBX-010 as a control on host tools**
  - Line: 38
  - Says: the controls of THR-23 ("Host tools execute project code …") end with "…, REQ-CONF-012, REQ-SBX-010".
  - True: as written today, REQ-SBX-010 ("The runtime shall not invoke a host compiler on generated code") holds only for the runtime process. A host tool is exactly a declared compiler (such as `cargo`) run on the model's code, confined, by the worker. Read bare, the cell says host tools are forbidden what they do.
  - Correction: once REQ-SBX-010 is reworded ([104]), qualify the citation: "REQ-SBX-010 (no compiler in the runtime process; a host tool's runs confined, in the worker)". Or drop it from the cell.
  - Status: confirmed

- **[169] Four "Verified by" cells name RFCs, not tests**
  - Line: 52 (THR-37), 53 (THR-38), 54 (THR-39), 55 (THR-40)
  - Says: "RFC 013's tests", "RFC 014's tests", "RFC 015's tests"
  - True: tests are named by requirement, as line 10 says ("Tests of REQ-x" means the tests that requirement carries). Tests named `req_sched_006_…`, `req_sched_007_…`, `req_conf_013_…`, `req_obs_009_…`, `req_sec_016_…` and `req_mdl_011_…` exist under `crates/` (for example `crates/mimlys/tests/daemon_served.rs`, `probe_drive.rs`, `registry_read_only.rs`).
  - Correction:
    - THR-37: "tests of REQ-SCHED-006, REQ-SCHED-007, REQ-CONF-013 and REQ-OBS-009" (keep the M7b report);
    - THR-38: "tests of REQ-SCHED-006";
    - THR-39: "tests of REQ-SEC-016";
    - THR-40: "tests of REQ-MDL-011".
  - Status: confirmed

- **[170] THR-06's note: the stored copy is three times the capture's bound**
  - Line: 62
  - Says: "A stream's whole copy is bounded by LIM-S4 or LIM-H4"
  - True: the stored copy is bounded by three times the capture's bound in force, because a replaced byte becomes at most three (REQ-PERS-005; `crates/mimlys-core/src/runtime/loop_.rs:2225-2244`).
  - Correction: "bounded by three times LIM-S4 or LIM-H4 (a replaced byte becomes at most three)".
  - Status: confirmed

- **[171] THR-18's residual is not in the accepted-residuals table**
  - Line: 33 (THR-18: "integrity deferred to DR-010"); the table at 112-137
  - Says: nothing in the residuals table.
  - True:
    - The audit is the SQLite store, owner-only (REQ-SEC-008).
    - A host tool cannot reach it: the data directory is refused as a read path (`crates/mimlys/src/config.rs:1495-1509`), and it lies outside every write set.
    - But any unconfined process of the same user can rewrite or delete it without a trace. Cryptographic integrity is deferred (DR-010).
  - Correction: add a row: "The audit can be rewritten or deleted by an unconfined process of the same user | Cryptographic audit integrity is deferred (DR-010); no host tool, script or built-in tool reaches the store. A tool server is such an unconfined process, and the model drives it ([the handoff](./implementation-handoff.md), item 3) | User, maintainers (DR-010)".
  - Status: confirmed

## docs/src/maintainers/repository-guards.md

- **[172] The external-design check is weaker than the page says**
  - Line: 233-235
  - Says: "every `REQ-`, `LIM-` and `THR-` id cited is defined …"; "every requirement appears in the external design (through its coverage table, §24)."
  - True:
    - `scripts/check-doc-refs.sh:21-22` searches the whole of `external-design.md`. A mention anywhere passes; §24 is not read on its own.
    - The ids are collected from `docs/src/maintainers/*.md` and from the records under `rfcs/` only (`check-doc-refs.sh:6`, `:12`). No page for users is read.
  - Correction: "every requirement is named somewhere in the external design (the check reads the whole page, not §24 alone)". Say that the citations checked are those of the maintainers' pages and of the RFCs and handoffs.
  - Status: confirmed

- **[173] The corpus harness: nothing fails when its doc comment drops the two ids**
  - Line: 394
  - Says: "the harness fails … (through `scripts/check-req-tests.sh`) when its doc comment stops naming REQ-SEC-013 and REQ-TEST-017."
  - True:
    - The script's list of requirements is a report only, and CI runs it without `--strict` (`scripts/check-req-tests.sh:8-12`, `:95-99`; `.github/workflows/ci.yml:382`).
    - REQ-TEST-017 is in `scripts/req-test-map.txt:9`, and other tests name REQ-SEC-013 too.
    - Only an invariant that no test names, or a malformed map, fails the job.
  - Correction: drop the clause, or say that `check-req-tests.sh` reports a requirement that no test names, and does not fail on it.
  - Status: confirmed

- **[174] "Downloads in the workflows" leaves out two downloads**
  - Line: 433-444
  - Says: "What a workflow downloads, and how a failed download ends:" (six items)
  - True:
    - `ci.yml:108-122` installs rypsok from crates.io with `cargo install --locked`, cached by version, OS and compiler.
    - `ci.yml:225` and `release.yml:153` install Rosetta with `softwareupdate`.
  - Correction: add rypsok (crates.io, `cargo install --locked`, cached by version, OS and compiler; see "The real rypsok") and Rosetta (`softwareupdate --install-rosetta`, Apple's own).
  - Status: confirmed

## docs/src/maintainers/releasing.md

These items are outside the page's section "The release" (33-160), which is written elsewhere. Line 372 ("Each form, and the chooser, points a vulnerability to private reporting") needs no change once [185] is done.

- **[175] The CI compiler is not pinned**
  - Line: 26-27
  - Says: "tools are pinned to a version (`mdbook`, `cargo-deny`, Verus, the rypsok the book names), never `latest`;"
  - True: every job but `msrv` and `verus` installs `toolchain: stable` through `dtolnay/rust-toolchain` (`.github/workflows/ci.yml:35-37`, `:620-622`). The action is pinned by hash, but the compiler is whatever `stable` is on the day of the run. So a new lint under `-D warnings` can turn `main` red with no change of its own.
  - Correction: add one line: the Rust compiler is not pinned; it is `stable` as it is when the job runs (except in the `msrv` and `verus` jobs).
  - Status: confirmed

- **[176] The rule that ties the mdbook version to the reader's options is not stated**
  - Line: 189 (the book job: "**mdbook 0.5.4** is installed …"), and 294 (the job `book-blocks`)
  - Says: the version, but not the rule.
  - True: a test reads every `cargo install mdbook --version V` in `book.yml` and `ci.yml`, and fails unless V is `book::MDBOOK_CHECKED`, the version the reader's options were checked against. The comment of `Reader::walk` must name that version too (`crates/mimlys/tests/book_blocks.rs:854-900`, REQ-ENG-009).
  - Correction: at 189, add: "The version is tied to the reader's options by a test (`book::MDBOOK_CHECKED`): to move mdbook, check the options again (the comment in `crates/mimlys/tests/book/mod.rs` says how), then move the workflows and the constant together."
  - Status: confirmed

- **[177] The model job does not run the pins test before every download**
  - Line: 429
  - Says: "The first steps of the model job run the same test on Linux and macOS before they download anything"
  - True: the model job restores the Rust cache and fetches the interpreter (`.github/workflows/ci.yml:627-642`) before `scripts/test-model-pins.sh` (`ci.yml:646-651`). The test does come before the downloads of the model and the engines.
  - Correction: "… run the same test on Linux and macOS before they download the model and the engines".
  - Status: confirmed

## docs/src/maintainers/glossary.md

- **[178] rypsok is compared but never named**
  - Line: 9 (and the table's heading at 72)
  - Says: "Where MCP or rypsok uses a word differently, the difference is stated at the end."
  - True: rypsok is an independent project, the MCP server that serves search (`README.md:12`; the reference page "External tools: rypsok"). This page never says so, and a new maintainer first meets it as a column heading.
  - Correction: add one clause: `rypsok (the independent MCP server that serves search, see [External tools: rypsok](../reference/external-tools.md))`.
  - Status: as reported (a question of clarity; the README's sentence was read)

- **[179] The worker runs three kinds of tool, not every execution**
  - Line: 15
  - Says: "The child process of the runtime that performs executions: the WASM sandbox and host tools."
  - True: the built-in file tools run in the runtime, not in the worker (the users' glossary, line 63; `install.md`, line 3).
  - Correction: "The child process of the runtime that runs `run_script`, `run_wasm` and host tools; the built-in file tools run in the runtime."
  - Status: confirmed

## CONTRIBUTING.md

- **[180] Rule 11 says the Upgrading page is exempt**
  - Line: 57
  - Says: "refuses in the pages of the book (but the Upgrading page and the records)"
  - True: `scripts/check-doc-rules.sh:47` and `:77` skip only the pattern for release asides in `docs/src/upgrading.md`. Rules 5, 6 and 9 still hold there. `repository-guards.md:313` says so.
  - Correction: "refuses in the pages of the book (but the records; the Upgrading page may name a release, and the other words are refused there too)".
  - Status: confirmed

## ROADMAP.md

- **[181] The date of the move to Wasmtime 60**
  - Line: 15
  - Says: "the move to 60 comes within that line's first year, by 2027-08."
  - True: RFC 019 says "the next long-term-support line (60, due 2027-08) within that line's first year, before 48's support ends (2028-08)" (`rfcs/done/019-the-contract-kept.md:168`). 2027-08 is when 60 is due, not the deadline of the move.
  - Correction: "60 is due 2027-08; the move comes within 60's first year, before 48's support ends (2028-08)."
  - Status: confirmed

- **[182] The review log's old home**
  - Line: 30
  - Says: "The CHANGELOG, this roadmap's table and the threat register's review log are updated."
  - True: each release's review is a row of Threat reviews (`docs/src/maintainers/threat-register.md:7`; `docs/src/maintainers/threat-reviews.md`).
  - Correction: "… and a row of Threat reviews is added." (If item 8 of the handoff reaches this section first, give it this change.)
  - Status: confirmed

- **[183] The 0.17.1 row has no RFC cell**
  - Line: 40
  - Says: the row has three cells under a four-column header.
  - True: RFC 021 shipped in 0.17.1 (`rfcs/README.md:50`).
  - Correction: add the cell `021`.
  - Status: confirmed

## CHANGELOG.md (the opening only; no released entry changes)

- **[184] The opening does not say that an entry stays as it was written**
  - Line: 3-14
  - Says: the opening states the contract's policy as it holds now. The 0.16.0 and 0.17.0 entries (lines 29 and 47) still say what would follow in a later major release.
  - True: released entries are kept as they were written (RFC 021 decisions 11 and 12). `ROADMAP.md:5-7` says where the project stands.
  - Correction: add one sentence to the opening: an entry says what was said at its release; what is planned now is in `ROADMAP.md`. Do not name 1.0 there (rule 9: only the ROADMAP names it).
  - Status: confirmed

## .github/ISSUE_TEMPLATE/feature.yml

- **[185] The feature form has no notice about private reporting**
  - Line: 5-7
  - Says: only "A change of design goes through an RFC, …"
  - True: the bug and question forms open with `**A vulnerability does not go here, and not in any public issue.** A way past one of mimlys's boundaries is [reported privately](…/security/advisories/new).` (`bug.yml:6-8`, `question.yml:6-8`). `releasing.md:372` says every form does.
  - Correction: open the feature form with the same notice.
  - Status: confirmed

## .github/workflows/ci.yml (comments)

- **[186] The comment on `check-req-tests.sh`**
  - Line: 380-381
  - Says: "Report only …: lists the requirements and invariants no test names; it fails the job only on a malformed map."
  - True: it also fails, with exit code 1, when no test names an invariant (`scripts/check-req-tests.sh:95-98`). `docs/src/maintainers/repository-guards.md:247` has this right.
  - Correction: "the list of requirements is a report only; it fails the job when no test names an invariant, and on a malformed map."
  - Status: confirmed

- **[187] The comment above `book-blocks-run` says the `check` job runs the test**
  - Line: 515-519
  - Says: "The test is also part of the `check` job's run (it is a test of the crate); this job runs it again alone"
  - True: the `check` job skips it by name (`ci.yml:65-71`). It runs only in `book-blocks-run` (`releasing.md:353-354`).
  - Correction: "The `check` job skips the test by name; it runs here alone, once per platform, with its output shown, …"
  - Status: confirmed

- **[188] The comment above `model-pins` says "on every platform"**
  - Line: 561-562
  - Says: "the model job below runs the same test on every platform before it downloads anything."
  - True: the step is skipped on Windows (`ci.yml:643-649`), and the model job fetches the interpreter before it (`ci.yml:638-642`).
  - Correction: "the model job below runs the same test on Linux and macOS before it downloads the model and the engines."
  - Status: confirmed

## .github/workflows/release.yml

- **[189] The header points to the wrong page**
  - Line: 6-7
  - Says: "What each job verifies is written in docs/src/maintainers/repository-guards.md."
  - True: it is written in `docs/src/maintainers/releasing.md` ("The release"). Repository guards only links there (`repository-guards.md:7`, `:45`).
  - Correction: name `docs/src/maintainers/releasing.md`.
  - Status: confirmed

- **[190] The draft release's notes use the project's internal role words**
  - Line: 495
  - Says: `--notes "Draft made by the release workflow from the tag ${TAG}, which the owner signed. The notes and the publication are the architect's."`
  - True: this text becomes public if a draft is published without `--notes-file`. The procedure always replaces it (`releasing.md:139`).
  - Correction: a neutral text, such as "Draft made by the release workflow from the signed tag ${TAG}. Its notes are written before it is published."
  - Status: confirmed

## .github/workflows/book.yml

- **[191] The header points to the wrong page**
  - Line: 4-5
  - Says: "What each job verifies is written in docs/src/maintainers/repository-guards.md."
  - True: it is written in `docs/src/maintainers/releasing.md` ("The book"). Repository guards only links there (`repository-guards.md:46`).
  - Correction: name `docs/src/maintainers/releasing.md`.
  - Status: confirmed

## crates/mimlys/src/cli.rs (help texts)

- **[192] The help of `task resume --extend-steps` and `--extend-deadline`**
  - Line: 420, 423
  - Says: "Raise the step budget (from `halted`)." "Move the deadline, e.g. `30m` (from `halted`)."
  - True: as in [16] and [49] (`crates/mimlys-core/src/task.rs:924-950`; `crates/mimlys/src/commands/task.rs:196-205`).
  - Correction: "The new step limit, above the current one (after a budget halt)." "The deadline becomes this long from now, e.g. `30m` (after a budget halt)."
  - Status: confirmed

## crates/mimlys/src/commands/init.rs (the template `init` writes)

- **[193] `admission_slots` counts executions, not steps**
  - Line: 44
  - Says: "# admission_slots = 2       # how many steps of yours may run at once, across every mimlys"
  - True: the key counts this user's executions across all runtimes (`crates/mimlys/src/config.rs:561-564`; LIM-X5; external design §19.3). A model request takes the engine gate, not a slot.
  - Correction: "# how many tool executions of yours may run at once, across every mimlys".
  - Status: confirmed

## Code comments

- **[194] `crates/mimlys-core/src/runtime/loop_.rs:2557`: the wrong requirement for the step budget**
  - Says: "a budget reached at this boundary halts the task (REQ-TASK-010)."
  - True: REQ-TASK-010 is about completion (`requirements.md:231`). Halting on LIM-T1, T2, T4 and T6 is REQ-DEC-010 (`requirements.md:316-319`).
  - Correction: cite REQ-DEC-010.
  - Status: confirmed

- **[195] `crates/mimlys-core/src/driver.rs:536-538`: "the store never says two tasks run"**
  - Says: "the task is set out of what LIM-X1 counts **before** the request is handled, so that the store never says two tasks run while the line is held"
  - True: the task is marked stepless in memory. In the store it is `running` while it waits (`driver.rs:565-570`; `place_decided`'s own comment: "it is `running` in the store, marked"). See [113].
  - Correction: say that the task is set out of what LIM-X1 counts, so that no step runs two tasks; the store shows it `running` while it waits in line.
  - Status: confirmed

- **[196] `crates/mimlys-core/src/observation.rs:32-33`: `total_bytes` is "Its full size"**
  - Says: "/// Its full size."
  - True: as in [105].
  - Correction: "The stream's size when known (a host tool's); for a script stopped at its bound, the bytes kept."
  - Status: confirmed

- **[197] `crates/mimlys-core/src/host_tool.rs:32-33`: the comment admits `host_write`**
  - Says: "`workspace_write` (writes only inside the workspace), `host_write`, or `external_read` exactly when `network` is `true`"
  - True: in this release the configuration refuses `host_write` for a host tool (`crates/mimlys/src/config.rs:290-302`; `HostToolEffect` has only `WorkspaceWrite` and `ExternalRead`).
  - Correction: say that in this release the configuration admits only `workspace_write`, and `external_read` with `network = true`; `host_write` is kept for later (RFC 011, deferred). This item does not cover the code of `check()` (251-258), which still accepts it.
  - Status: confirmed

- **[198] `crates/mimlys-exec/src/confine/linux.rs:16-17`: "The one `unsafe` block"**
  - Says: "The one `unsafe` block is the `pre_exec` hook that puts a host tool's process into the `tool` cgroup between fork and exec"
  - True: there are three `unsafe` blocks, each a justified `pre_exec` hook: the cgroup join (`linux.rs:269`), the `prlimit64` rlimit (`:301`) and the second Landlock layer (`:857`).
  - Correction: "The three `unsafe` blocks are `pre_exec` hooks between fork and exec: the `tool` cgroup join, the rlimit and the second Landlock layer (REQ-CONF-010)."
  - Status: confirmed

- **[199] `crates/mimlys-exec/src/builtin/read_file.rs:94-95`: the comment repeats the cut-line claim**
  - Says: "a following read starts at the line after `line_range`."
  - True: as in [76].
  - Correction: "`line_range` ends on the last line returned, cut or not; a following read that wants the rest of a cut line starts at that line."
  - Status: confirmed

- **[200] `crates/mimlys-mcp/src/lib.rs:14`: REQ-MCP is §20**
  - Says: "`docs/src/maintainers/requirements.md` §21 (REQ-MCP)"
  - True: REQ-MCP is §20 (`requirements.md:1069`). §21 is the operator interface (`:1122`).
  - Correction: "§20 (REQ-MCP)".
  - Status: confirmed

- **[201] `crates/mimlys-core/src/tests.rs:51`: the REQ-ENG-004 test cites the wrong section**
  - Says: "REQ-ENG-004 (external design §21)"
  - True: the panic rule is external design §20.1. §21 is Security.
  - Correction: "external design §20.1".
  - Status: confirmed

- **[202] `crates/mimlys/src/messages.rs:7`: the daemon is no longer Linux's and macOS's only**
  - Says: "What Windows uses of it is nothing yet (the daemon is Linux's and macOS's in this release)."
  - True: a Windows daemon exists, over a named pipe (`crates/mimlys/src/daemon.rs:29-33`; `crates/mimlys/src/daemon/pipe.rs`).
  - Correction: the comment must not say the daemon is Linux's and macOS's. Say why the `allow(unused_imports)` stays, or remove the reason it no longer has.
  - Status: confirmed

- **[203] `crates/mimlys/tests/plat_filesystem.rs:8-10`: "these tests do not carry its identifier"**
  - Says: "The requirement stays listed in `scripts/req-test-map.txt`'s report until every clause is tested on every platform, so these tests do not carry its identifier."
  - True: the file's own doc comments name REQ-PLAT-004 (line 1 and others). `scripts/req-test-map.txt` does not list REQ-PLAT-004; it lists only REQ-PLAT-002 (line 11).
  - Correction: drop the sentence; the tests name REQ-PLAT-004.
  - Status: confirmed

- **[204] `crates/mimlys/tests/m4_demo.rs:586`: "End to end" moved**
  - Says: "(external design §22.5, \"End to end\")"
  - True: the definition is now at `docs/src/maintainers/releasing.md:396`.
  - Correction: "(releasing.md, \"End to end\")".
  - Status: confirmed

- **[205] `crates/mimlys/tests/first_hour.rs:276`: the quoted phrase is gone from §19.6**
  - Says: "(external design §19.6, \"nothing of yours is touched\")"
  - True: §19.6 now says "The demo reads nothing else of the person's configuration, and never opens the person's store" (`external-design.md:1751`).
  - Correction: quote that sentence of external design §19.6, or drop the quotation.
  - Status: confirmed

- **[206] `crates/mimlys/tests/backend_no_proxy.rs:1-3` and `:30`: words the page no longer has**
  - Says: "\"Requests to the model backend never go through a proxy: the engine is on this machine\""
  - True:
    - The page now says "Requests to a model backend never go through a proxy." (`docs/src/reference/configuration.md:649-650`).
    - The rule's home in the design is the threat register's line 70 ("no proxy and no redirect"), not REQ-MDL-010.
  - Correction: quote the current sentence, and at line 30 cite the threat register's line beside REQ-MDL-010.
  - Status: confirmed

- **[207] Amendment markers that no longer resolve**
  - Line: `crates/mimlys-core/src/native.rs:295`; `crates/mimlys-core/src/native/tests.rs:151`, `:200`; `crates/mimlys-core/src/runtime/tests.rs:3452`, `:3548`, `:3581`; `crates/mimlys-core/src/runtime/tests/interrupt.rs:208`; `crates/mimlys-core/src/runtime/tests/native_context.rs:364`, `:501`; `crates/mimlys-model/src/openai.rs:1282`; `crates/mimlys/src/daemon/socket/tests.rs:203`; `crates/mimlys/tests/native_tool_calls.rs:162`
  - Says: for example "REQ-SEC-011 (as amended 2026-11-07)", "REQ-DEC-003 (amended)"
  - True: the requirements and the external design no longer carry amendment markers. The current text supports each claim.
  - Correction: drop the markers ("REQ-SEC-011", "§7.2").
  - Status: confirmed (the twelve lines were found; the claims are as reported)

## Where the points marked "written elsewhere" are

An item that says a part is "written elsewhere" touches a point that has its own item. Leave that part to it:
1. The profile key `promote`: [the handoff](./implementation-handoff.md), item 1; the program's half, 022b item 1.
2. The ceiling is one: the handoff, item 2.
3. A tool server runs with your rights: the handoff, item 3; the measurement, 022d item 2.
4. A written `secrets` or `materialize` list replaces the shipped one: 022b item 2 (the note and the configuration page).
5. The approval card's notice of what it removed: 022a item 1. What the model reads from a file (REQ-CTX-008): waits for the owner (RFC 022, "Not in this RFC"); leave REQ-CTX-008 as it is.
6. The dependency step's card and network: 022a item 2; its snapshot: 022d item 3.
7. The resumption notice: 022b item 3.
8. The model's time limit: 022b item 4.
9. Block sharing on macOS and Windows: 022c item 1.
10. The order at start: the handoff, item 4.
11. The JSON shapes of a pending approval and question, and the four commands without a row: the handoff, item 33.
12. How a release is cut and published: the handoff, item 8.
13. The workspace's limits at the boundary, a newer store's error kind, omitted links: 022b items 5 to 7. Windows profiles, a host tool's tree, clause F: 022c items 2 to 4.
14. Whether an edited profile reaches running tasks (REQ-CAP-010): waits for the owner; leave REQ-CAP-010 as it is.
15. The sentences the code has outgrown (REQ-TASK-005's cancel, REQ-MDL-011 under a daemon, REQ-TOOL-006's cap, the failure reasons): the handoff, item 5.
16. The threat reviews' 0.17 row and the contract's default: the handoff, items 6, 7 and 28.
17. The new checks: [021f](../021f-the-checks-that-would-have-caught-it/implementation-handoff.md).
