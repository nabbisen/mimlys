# Handoff 021e: the pages made true again

**Status.** Open (2026-12-31). [RFC 021](../../done/021-the-documentation.md) Amendment 3, points 1 to 10.
**Base.** `main` at the commit that carries this handoff.
**Documentation only.**
- Where a point has a half in the program, that half is [RFC 022](../../accepted/022-the-program-held-to-its-decisions.md)'s handoff, named in the item.
- This handoff runs beside 021f (the checks) and 022a to 022d (the program). Where both change one page (the CHANGELOG, a page whose rule changes in 022), land after the other, or say how the two meet.

## The rule of this handoff

Amendment 3 sharpens decision 1. For each item:
- read the code at the lines given, and the RFC named;
- if the code and the RFC disagree, and the item does not already say which one holds, stop on that item and say so in the request.

Every item was found by an independent audit, and most were re-read in the code; their evidence is given, but they can be wrong. An item you find wrong is reported as wrong, not done.

Line numbers are those of `0.17.1`.

The items are in two places:
- this file, for the points Amendment 3 decides and the rules and facts the rewrite lost;
- [the corrections](./the-corrections.md), for every other page that says what the program does not, grouped by file.

## Items

### A. The points Amendment 3 decides

1. **The profile key `promote` is retired** (point 1; the owner's "A"). Promotion is your command under any profile; it shows its diff and asks first. The model cannot promote (REQ-SEC-015). The key `promote` is accepted and has no effect, and `mimlys check` says so when a file sets it (022b item 1).
   - Say this in:
     - REQ-CAP-009 (`requirements.md:362-364`): `project` stops being "workspace plus promotion"; the shipped profiles differ by what the model may do;
     - external design §9.2's table (`external-design.md:513-515`);
     - `reference/configuration.md:81`, `:546` and `:566`;
     - THR-40;
     - REQ-MDL-011's "a profile that cannot promote": the probe never promotes; say that instead.
   - `when-something-goes-wrong.md:28`: the `denied` cause "a promotion the profile does not allow" goes.
   - The `denied` reasons' tables (`reference/decisions-and-tools.md:74`, `how-a-task-runs.md:358`): `promote_not_allowed` stays in the list, marked as one this release never sends, as external design §6.4 already says.
2. **The ceiling is one** (point 2). REQ-CAP-003 (`requirements.md:342-344`) and external design §9 (`:508`) say the ceiling bounds grants "per profile". The policy has one `[policy.ceiling]` (`policy.rs:43`, `:229`; checked alone at `control.rs:1738-1743`), as the configuration page (`:60`) already says.
   - Say: the administrator's policy bounds, in one ceiling, the grant kinds, roots, domains, tools and budgets a task may have. A profile is the set a task starts with, within it. A grant beyond the ceiling is refused with `denied`, whoever requests it.
   - The budgets: say which the ceiling bounds (today `max_steps`; read `policy.rs` for the others).
   - REQ-CAP-005's "cancel on revoke" option does not exist (`control.rs:1887`); say what a revocation does.
3. **A tool server runs with your rights** (point 3). An MCP server is started with a cleared environment, its own session (a Job Object on Windows) and the data directory as its working directory, and nothing else (`crates/mimlys-mcp/src/client.rs:228-249`, `crates/mimlys/src/config.rs:447`). It is not confined. RFC 014 accepted that (its point 83). Say it plainly, without alarm:
   - **README.md,** the bold sentence "your own files change only through a promotion you approve…": true of everything the model does through mimlys's own tools and sandbox. Add that a tool server you declare (such as rypsok) is your own program and runs with your rights, as any program you start does.
   - **`what-mimlys-may-do.md`** (`:20`, `:28`, `:50-62`): a section on tool servers:
     - what mimlys controls: which tools are shown, the effect each declares, the approval of every `external_write`, the domains it passes on;
     - what it does not: what the server process itself reads, writes or sends. A `web_search` query, the model's own text, leaves the machine through the server without a `network` grant;
     - how to narrow a server's rights: rypsok's own guide (link it; the letter of 2026-11-11 to rypsok promised this pointer);
     - its working directory is the data directory.
   - **`reference/external-tools.md`:** the same, short, where the page says "before anything leaves the host"; that sentence must not read as if the server were confined.
   - **The threat register:** a row for the server process itself (it covers today only what a server returns and declares: THR-10, THR-25, THR-26). Give its controls (the cleared environment, the session, the daemon's refusal of its own tree, THR-39) and its residual: the server has the user's authority. Its revisit trigger is RFC 022 decision 16's measurement.
4. **The start recovers, then checks** (point 4). External design §16.3's diagram (`:1121-1133`) and `architecture.md:102` put the integrity check first. The code recovers first (`crates/mimlys/src/app.rs:1033-1116`):
   - tasks, then promotions, deletion journals and snapshot journals;
   - then it removes the blob files a crash left;
   - then it runs `integrity::check`.

   Handoff 004c chose that order. Say the order and why: the check reads the snapshot rows that the journals repair, and a restore verifies its backup's manifest and every object's hash before it changes anything (`crates/mimlys/src/workspace/snapshot.rs:460-475`). §16.3 also gains the three steps it leaves out: removing a fitness probe's leftovers, finishing deletion journals, removing stray blob files.
5. **Sentences the code has outgrown** (point 5). Each says what the code does:
   - **REQ-TASK-005** (`requirements.md:209`): a pause takes effect at the next step boundary. The step in flight finishes, its model request and its action included (`in_flight.rs:45`). "A model request in flight is cancelled" goes. (The clause on the runtime notice stays; 022b item 3 makes it true.)
   - **REQ-MDL-011** (`:1064`): under a daemon, the probe runs through the daemon and is refused only while a task runs there (external design `:1680`, `tests/daemon_served.rs:1573`).
   - **REQ-TOOL-006:** an execution's deadline is the tool's default, bounded by the task's remaining time (`hooks.rs:220`). There is no profile's cap. Also fix the comment at `validate.rs:42`.
   - **External design §5** (`:226`, `:271`): no failure reason `unrecoverable` or `workspace_lost` is produced. The only `fail` is the model giving up (`loop_.rs:1515`). A fault leaves the task `running` (stalled under a daemon), as `:151-155` already says. The reasons stay in the covered vocabulary, marked as ones this release never sends.
   - **External design §19.5** (`:201`, `:1723`): "a client never says it does not know" goes. `answer_lost` says the request may have taken effect (`:1662`; `crates/mimlys/src/client.rs:125-145`).
   - **REQ-SCHED-007** (`:853`): the wait for the engine's gate is bounded by the task's deadline, and LIM-M1 starts when the request is sent (`loop_.rs:705-727`; external design `:1453-1456`).
   - **REQ-SBX-001 and REQ-SBX-010:** "only in WebAssembly" and "no host compiler" have the declared host tools as their stated exception, as external design `:49` says. THR-23's row agrees.
   - **REQ-SEC-015, P2, B8 and §14.5:** see item 10 below (both commands that write your project). `architecture.md:115` says the same.
6. **The two records restored** (point 7):
   - the threat reviews' 0.17 row (item 28 below);
   - the release candidate's rule (item 30 below).
7. **The contract's default** (point 8). External design §22 (`:1963`) says what the document names is covered unless the contract page marks it not covered. The contract page (`:69`) and §22.6 say only what the table marks is covered. The table's reading holds:
   - §22 says so;
   - `limits-and-defaults.md:10` stops implying that the limits' defaults are covered, except LIM-O11's, as the contract page has it.
   - The contract page lists `MIMLYS_WORKER` once, as not covered.
8. **A release, cut and published** (point 10). A maintainers' page, or a section of "Landing and releasing", says how a release is cut, from the release commit to the crates. Today the steps exist only in a maintainer's notes. Write them as they were done for 0.17.1:
   - **The release commit:**
     - `[workspace.package] version` and the five `=` pins between the crates;
     - the CHANGELOG's date and lead;
     - `upgrading.md`'s section;
     - ROADMAP;
     - the contract's and the records' as-of lines;
     - the threat reviews' row;
     - the RFCs moved;
     - `RELEASE_RUSTC` and its comment naming the tested run.

     It goes as a pull request, which runs the release workflow's dry run.
   - **"The readiness check"** (`releasing.md:22`, undefined today): say what it is. It means:
     - main's CI green on the release commit, every platform;
     - the skip baselines unchanged;
     - the `verus` result and the pin's age;
     - `cargo deny`;
     - the walk of the candidate, if there is one.
   - **The signed tag:** `git tag -s X.Y.Z` on the commit on `main`, with the key `.github/release-signing-key.asc` names, and `git tag -v`. Then the push of the tag. How the key is changed: the key file and the workflow's check, in one reviewed change.
   - **The draft, checked before it is published:**
     - `SHA256SUMS` against each archive;
     - `gh attestation verify` for each, naming the tag and `release.yml`;
     - then `gh release edit … --draft=false --latest`.

     A pre-release: `--prerelease`, never `--latest`. Read whether GitHub refuses `--latest` on a pre-release, and say what holds (item 30).
   - **The crates:**
     - `cargo publish --workspace --locked` from a clean checkout of the tag (cargo orders the six crates);
     - then the registry's versions checked;
     - and a clean `cargo install mimlys --version X.Y.Z --locked`.

     The registry token is the maintainer's, never in CI.
   - **The book:** its workflow is run by hand after the release (`workflow_dispatch`), and the root checked.
   - **Who watches the monthly interpreter rebuild,** and what is done when it fails.
   - **The threat register:** a row for the crates.io path (THR-12 covers only the signed, attested archives). Its residual: what the registry holds is what a maintainer uploads, and nothing ties it to the signed tag but the procedure above. `install.md:124`'s `cargo install` path says so in one line.
### B. The rules and facts the rewrite lost (the design pages)

9. **The macOS read set** (§13.3, `external-design.md:828`). The old line pointed to [RFC 011](../../done/011-confinement-backends.md) Amendment 2, settled point 8; the new line says only "one more file". State the set in §13.3 the way Linux's is stated:
   - the system read set: the list in RFC 011, line 88;
   - exactly one mach service, `com.apple.bsd.dirhelper`, and the rule that a service that can reach a network or the user's secrets is never admitted (the amendment's point 8, line 76);
   - the explicit `mDNSResponder` deny of the offline profile, `(with no-report)`;
   - the self-check (`seatbelt_missing`, `seatbelt_ineffective`);
   - a command judged against its own declaration only.
   
   Read each against `crates/mimlys-exec/src/confine/macos.rs:77-114, 356-417, 672-712` and state what the code does. 021f ties the code's lists to this text.
10. **What writes your project.** REQ-SEC-015 (`requirements.md:966-968`, title included), principle P2 (`:80`), B8 (`:136`) and external design §14.5 (`external-design.md:969`) say promotion alone. INV-10, §1.1 and RFC 006 decision 5 say promotion and its rollback (`rollback --promotion`), which is what the code does (`snapshot.rs:1095`). Name both everywhere.
11. **REQ-PERS-004** (`requirements.md:757`): "where the effect is reversible" goes. The snapshot is taken before every write effect (`loop_.rs:2343`, `action.rs:50-55`; REQ-WS-004; RFC 004 decision 3).
12. **REQ-CLI-005:** the limit "where the process drives the task" applies to the Windows console's close as it does to SIGHUP (`follow.rs:812-816`, `:872-880`; external design §19.2; RFC 014).
13. **LIM-W3's range** (`limits-and-defaults.md:100`): "64 KiB – 1 GiB", the bound within which a later release may move it, with "no key" (Amendment 1 point 5: "No change").
14. **§18's `detail` keys.** Six keys left the error object: `min`, `max`, `allowed` (`invalid_request`), `id` (`not_found`), `ceiling` (`denied`), `reference` (`internal`). Read the code first:
   - if none is emitted (the audit found them only in the rejections sent to the model), §18 stays as it is;
   - the CHANGELOG records the correction (item 34);
   - "an `internal` error's `detail` is never a stack trace" comes back, if the code holds it (read `app.rs` and the output of an internal error).
15. **§19.4:**
   - `external-design.md:1531` says that a task recovery resumes on its own gets no model-change notice. RFC 019 decision 4, REQ-MDL-010 and §20 say it does, and the code gives it (`follow.rs:1428`). Make §19.4 agree.
   - `:1533` gives "a key by reference that the environment does not hold" as a cause of `backend_unusable`. A missing `env:` secret stops the whole configuration at load (`config.rs:1286-1350`), as the configuration page says. Fix §19.4.
16. **REQ-CONF-005** (`requirements.md:543`): macOS sets no rlimit (RFC 011 Amendment 2 point 7 rejects `RLIMIT_NPROC`; read `confine/macos.rs`). Say what bounds a macOS execution.
17. **REQ-TEST-018** (`requirements.md:1343`), "a required CI job". `releasing.md:15` says no job is a required status check, by the owner's decision. Say what "required" means: the job runs on every change, and a red one blocks the landing by the maintainers' rule.
18. **REQ-SBX-007** (`requirements.md:503`) claims an on-disk cache of compiled interpreters; there is none (RFC 005 decision 6 was never built, and `Module::deserialize` is `unsafe`, which REQ-CONF-010 confines). Use the external design's words: compiled once per worker process.
19. **REQ-PRIV-001** ("only the workspace and granted host paths enter an observation") and **external design `:486`:** `host_read` and `host_write` grants are refused (Amendment 1 item 1), and observations also carry a host tool's output and a tool server's result. Name what enters an observation, and what a host tool reads.
20. **REQ-WS-003** (`requirements.md:616`): "from reading … unless the profile grants them explicitly". No profile key grants an exclusion. Stage 7 refuses to read an excluded path (read `validate.rs`). Say what holds.
21. **§14.6** (`external-design.md:974`): LIM-W1 is not read from the latest snapshot. It is the size of the workspace's tree, walked at the step boundary and before a write (`workspace.rs:740-744`, `:401-410`; `loop_.rs:2599`, `:446`), build outputs included. Say so.
22. **§13.1's 177 MiB:** say what RFC 021 decision 8 says, measured on 0.7's development, 2026-10, as the requirements and the register already do.
23. **The walk does not nest** ("a tree of any depth is read in the same stack"): it is now only in a comment (`walk.rs:5-6`). It belongs in §14.3 or §14.4.
24. **External design §22:**
    - "a store of an earlier release reads with no mark" was "of 0.9.0 or later". Read the tests of an older store. If nothing tests a store older than 0.9.0, the old words come back.
    - The map of schema versions to releases (event 1 before 0.9.0, action 1 before 0.8.0) comes back; it is now only in `task.rs:445-462`.
25. **Two rules of the fitness probe** live only in the command-line page, which decides nothing (architecture §5): "its tools take no admission slot", and it "writes no event into the history of your tasks" ([RFC 015](../../done/015-adaptive-effort.md) decision 5, its Amendment 1 item 7). Put them in REQ-MDL-011.
26. **`function_name_reserved`, and the function name's characters** `^[A-Za-z0-9_-]{1,64}$` ([RFC 012](../../done/012-decisions-as-native-tool-calls.md) decision 2): in the code (`native.rs:86-137`), on no page. External design §6.4 lists the reason, and the rule goes where native tool calls are described.
27. **The configuration file is TOML 1.0** ([RFC 020](../../done/020-current-dependencies-and-the-panic-rule.md) decision 1 rests on it): §19.1 says so.
28. **The threat register:**
    - The post-quantum residual gets back its second trigger: "when rustls drops ring's default provider (0.24)". `tls.rs:30-37` keeps the deprecated provider.
    - Threat reviews' 0.17 row (`threat-reviews.md:29`) was rewritten in the move, against the page's own rule (`:4`: each row stays "as it was written then"). It points to a CHANGELOG section that does not exist, and lost the review's facts and the residual's second trigger. Restore it as it was written: the text of `0.17.0:docs/src/maintainers/threat-register.md:93`, word for word, in this page's columns.
29. **Repository guards and Landing and releasing:**
    - "If merging ever moves to pull requests, every job becomes a required check together, as one decision" comes back.
    - `releasing.md:11`, "A change is a pull request", is made true. A change is reviewed as a pull request; a maintainer lands a series by fast-forward after `scripts/check-dco.sh` accepts it, since the `dco` job runs on pull requests only.
    - "A plain `cargo test --workspace` (default features) skips the suites that need test binaries; the gate is `--all-features`" comes back.
30. **A release candidate** (old §22.1): "is never published as the latest, and its draft is deleted when its walk-through is done". `releasing.md:43` keeps neither, and its publish command (`:139`) uses `--latest`.
    - Restore both, and give the command for a pre-release.
    - Read first whether GitHub refuses `--latest` for a release marked pre-release, and say what holds.
31. **`milestones.md`'s acceptance rows** say "every requirement marked M1 …", and the marks left the headings. Give each milestone's list of ids, from `1ab0b16`'s headings.

### C. The pages for users

32. Each was checked against the code by the audit. Several are also items of [the corrections](./the-corrections.md); do each once, and say in the request which:
    - **How a task runs** (`:499-502`): "a host tool writes only the paths a `host_write` grant names" is the sentence Amendment 1 withdrew. Use its words: "and a host tool writes only inside its own task's workspace and temporary directory". (Security: no grant widens a host tool's writes.)
    - **`model probe`'s unknown backend** (`cli.md:465`) is `invalid_request`, not `not_found` (`probe.rs:146` → `backends.rs:257-262` → `app.rs:224`).
    - **`argument_not_allowed`** carries `argument` and `value`, **or** `max` (`rejection.rs:690-717`). Fix `decisions-and-tools.md:94-96` and `how-a-task-runs.md:343`.
    - **Storage** (`storage.md:303`): to read a store a newer release wrote, use 0.13 or later; to go on with its tasks, the release that wrote them (as `upgrading.md:174`).
    - **`model probe`'s classes** (`cli.md:447-449`): `incomplete` and `plans_only` carry how the probe ended (`probe/classify.rs:144-160`).
    - **`init` with no terminal** (`cli.md:249-251`): the refusals apply with `--engine` or `--url`. With neither, `init` writes the file with no model and refuses nothing (`init.rs:398-412`, `:428`).
    - **Your model** (`model.md:102-105`): 16 384 tokens was the measured setting; the need at the defaults is about 13 649 (`model.md:153-157`; `context_warning` in `backends.rs`).
    - **Decisions and tools** (`:287`): "the four write tools" names three. Delete "four".
    - **Storage, outside the data directory** (`storage.md:13-14`): "one thing, the registry" is false on Windows. The sandbox's profile and the permissions it holds on folders are outside too, and `mimlys toolchain revoke --all` removes them (external design §13.3).
    - **Host tools on macOS** (`host-tools.md:338-339`): the confinement is verified on Apple silicon and is not tested on Intel hardware (REQ-PLAT-002 requires saying so).
    - **The data directory's protection:** the configuration page loses the mode 0700, the owner-only DACL set in the call that creates it, and the refusal of a directory another account owns. One sentence, linked to Storage.
    - **A remote backend is said** in `status`, in the task's versions and in `runtime.started` (`event.rs:484-489`; REQ-SEC-010). One line under "Where a backend is".
    - **Where a host tool writes** (`configuration.md:579-580`, `:590`): its workspace and its temporary directory.
    - **`rollback --promotion` at a terminal** asks a second question before it overwrites paths edited since the promotion (`rollback.rs:60-63`). Say so where the command is described.
    - **Signals** (the command line's section): SIGHUP and the Windows console's close, as REQ-CLI-005 and §19.2 have them.

33. **The JSON shapes a program reads to answer you.** `pending_approval` and `pending_question` in `--json` (`task show`, `run`, `events`) are described on no reference page. `cli.md:1618` and `:1712` give only `.arguments`. The contract page (`:22`) says the reference covers each `--json` document field by field, and a partner's integration rests on these fields.
    - Give both field by field: `rendered` (`{lines: [{label, value}]}`), the approval's id and its binding, the question's text and choices. Read external design §10.2 and the serializers in `approval.rs` and `question.rs`; the page follows the code, and links §10.2.
    - Give rows in the JSON table to the four commands that have none: `daemon start` (also what it prints, what it does when a daemon already runs, and its two-minute bound), `toolchain list`, `toolchain grant` and `toolchain revoke`.
    - 021f item 1 adds the check that would have caught them.

### D. The record

34. **The CHANGELOG,** under a new section for the next release:
    - §18 no longer lists six `detail` keys no code emits (item 14 decides);
    - the contract page names five Windows variables of the worker (`TEMP`, `TMP`, `USERPROFILE`, `LOCALAPPDATA`, `APPDATA`) that the code has set since 0.16.0. Neither changes behaviour;
    - the contract page's default (item 7);
    - under "Fixed", the pages corrected, in one line per page group.

## Checks

`scripts/check-rfcs.sh`, `check-doc-refs.sh`, `check-doc-rules.sh`, `check-book-blocks.sh`, `check-req-tests.sh`, and the tests that read a page (`cargo test --workspace --all-features` runs them). CI on the head.

## What to return

`.git-exclude/review-requests/021e-the-pages-made-true-again/README.md`:
- for each item here and in [the corrections](./the-corrections.md): done, or wrong (with what you read);
- the RFC and lines you read for each change of meaning;
- every move, from where to where;
- the CI run of the head.
