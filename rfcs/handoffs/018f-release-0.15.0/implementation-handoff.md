# Handoff 018f — Release candidate 0.15.0

**Status (2026-12-14, done): §1 landed at `45c1585` (#301); Part A with 018f-2 landed at `835807a` (#303), tagged `0.15.0-rc.1`; 018f-4 landed at `211c957` (#309); `serde` 1.0.230 landed at `eeae602` (#314); 018f-5 landed at `82087fa` (#311); the walk-through done by the architect (RFC 018 decision 10, amended), its entries are 018f-6; 018f-6 landed at `72a4655` (#315); Part B landed at `6569cca` (#307). **0.15.0 was released on 2026-12-14:** the release commit `4becfd2`, the signed tag `0.15.0`, the archives attested, the six crates on crates.io. Handoff 018f is done.** `serde_json` 1.0.157 landed at `5bb093f` (#302). **The owner authorized the pre-release `0.15.0-rc.1` on 2026-12-08.**

**Scope.** `ROADMAP.md`, "Release 0.15"; RFC 018's 018f row. 018a to 018e and 018g are landed on `main` with every follow-up (018b is done at `d6391a9`).

**The owner authorized preparing the release on 2026-12-07.** The tag, the publish and the GitHub release are the architect's after the candidate's review, and wait for the owner's Go.

**Model.** Handoff 014e (0.14.0), with two differences.
- **The archives are new.** 0.15.0 is the first release with ready-made archives (018c).
- **The owner's walk-through comes before the tag** (RFC 018 decision 10).

So the work comes in two parts:
- **Part A, now:** the candidate, at the version `0.15.0-rc.1`.
- **Part B, after the walk-through:** the commit that makes it `0.15.0`.

Nothing is private, so the candidate branch is pushed for CI as usual.

**The machine's limit:** the handoffs' common rule, nice 40 and the thermal guard. Read the temperature in its own command.

## How the release goes (for the order; the steps after A are not yours)

1. **Part A** is reviewed and landed on `main`.
2. **The owner signs `0.15.0-rc.1`** on that commit (authorized 2026-12-08). The release workflow's tag path then runs for the first time on a tag that is not the release.
   - **The draft it makes is marked pre-release.** It is never the latest.
   - **Its archives are what the walk-through installs.** The draft is deleted when the walk-through is done (external design §22.1, amended).
3. **The walk-through** (scope §5).
   - **Who and how** (amended 2026-12-13, RFC 018 decision 10): the architect, from the README and the book at `/dev/` alone. Linux in full, with a real model; macOS and Windows by reading. The owner may walk a platform, and nothing waits for it. Until the tag, the book's root is 0.14.0's.
   - **What comes back:** two lists, every stumble and every place where something the page did not say was used.
   - **Then:** the architect turns each entry into a fix or a stated limit. The fixes come to you as follow-ups 018f-N.
4. **Part B** is reviewed and landed. The owner gives the Go and signs `0.15.0`. The architect publishes the draft and the crates.

**If the owner had signed no pre-release** (not the case; kept for the next release):
- the candidate is at `0.15.0` from the start, and Part B is only its last commit;
- the walk-through installs from a pull request's dry-run artifacts, which are kept for three days.

The review says which way it goes.

## 1. The floors step fails closed (from the review of 018c-2; external design §22.1, amended)

In `.github/workflows/release.yml`, the step "what the binaries ask of the machine, and the floors". It runs on this branch's pull request, because the branch changes the workflow.

1. **The glibc limit is the floor the book states, 2.34,** not the runner's 2.35.
   - **Why:** the Install page, the README and getting started all say "glibc 2.34 or later". A binary that asks for 2.35 passes today's check, and the page is then wrong.
   - **Change:**
     - one value, named once in the step, such as `GLIBC_FLOOR=2.34`, with a comment that the Install page states the same;
     - the workflow's two comments that say 2.35 (the build job's and the step's) corrected.
2. **A runner whose system the step does not know fails.**
   - **Why:** the `case "$RUNNER_OS"` has no `*)` arm. A system it does not know checks nothing, and the step passes.
   - **Change:** a `*)` arm that names the system and fails.
3. **A Windows binary in which no DLL name is found fails.**
   - **Why:** a read that found nothing (a wrong path, a packed file, a grep that matched nothing) says "ok: no vcruntime or msvcp DLL".
   - **Change:** `kernel32.dll`, matched case-insensitively, must be among the names. Every Windows program imports it. The failure says that the file was not read.
4. **Linux, the same rule:** a binary in which no `GLIBC_` symbol is found fails already (`-z "$highest"`). Keep it, and say so in the comment.

**Shown, not argued.** On the pull request's dry run, show each refusal once, each on a throwaway commit of its own:
- the limit set to 2.33 (Linux fails, naming the binary's 2.34);
- `RUNNER_OS` taken as an unknown name (every job fails at the `*)` arm);
- the required name changed to one no binary has (Windows fails).

Give each run's id and the failing line. Then revert the throwaway commits, so that the branch's last dry run is green.

## 2. Versions and the CHANGELOG

**Versions.**
- **Part A:** make every crate `0.15.0-rc.1`, with every inter-crate pin and `Cargo.lock` agreeing.
- **Part B:** `0.15.0`.
- **The tag must equal the workspace version** at its commit (`scripts/verify-release-tag.sh`). Check that nothing in the code or the tests reads the version as three numbers only. `--version`, `status`, the probe's report, the daemon's greeting and the MCP client's name all carry it.

**`RELEASE_RUSTC`.** Set it to the `rustc` of this branch's green CI run, as the workflow's comment says. Give the run's id and the line of its log that names the release.

**The section.**
- **Part A:** it stays `## [Unreleased]`.
- **Part B:** it becomes `## [0.15.0] - <date of the green run>`.

**It describes 0.15.0 against 0.14.0, not the history of the branch.**
- **Entries this release corrected within itself are folded into one,** so that a reader learns the final behaviour once. Examples:
  - 018a-5's "error kinds again … this release's own earlier change in the same unreleased section, corrected";
  - 018a-4's corrections of 018a.
- **Handoff numbers stay as references.**
- **No behaviour is dropped.** List in the request what you folded into what.

**`### Security` leads.**
- **Wasmtime 50.0.4 stays first** (written; check it against `Cargo.lock`).
- **What 0.15 adds, in a user's words, with each residual:**
  - **the release archives:** what they are built from; what a user checks (`SHA256SUMS`, `gh attestation verify`); what neither check proves. The owner's signed tag is the human approval;
  - **`mimlys init`'s look for an engine:** it connects on loopback only, to llama-server's and Ollama's ports, and only when asked;
  - **`mimlys demo`:** a directory of its own under the data directory, no engine, no network;
  - **`SECURITY.md`:** the way to report a vulnerability privately.
- **What 0.15 fixes:** say whether any fix closes a vulnerability of 0.14.0, from the review files of 0.15 (`handoff-018a` to `handoff-018b-13`, `handoff-018c*`, `handoff-018d*`, `handoff-018e*`, `handoff-018g*`; not `audit-*` or `scope-*`).
  - If none does, say so in one sentence, and do not invent one.
  - A task that a daemon never drove (018b-11) is a defect of availability, not of confinement; say which you judge it.

**"Changed" leads with what an upgrading user meets first:**
- **ready-made archives,** and the Install page that checks them (the entry is under "Added"; this is one line that points to it);
- **error kinds, for scripts that read `kind`:** what said `internal` and was not a defect now says `invalid_request` or `unavailable`. List each, as one table or one list, after folding;
- **`status` opens with `ready`, `reason` and `next`** (additive in `--json`);
- **`recovery.auto_resume` is honoured at a daemon's start only** (018b-12). An embedded command no longer resumes a task at its start.
  - It is under "Fixed" today. Keep it there, and add one line under "Changed": a person who set `auto_resume` and uses no daemon sees a different start.
- **the approval card's `[r]eject` follows the profile's `on_reject`** (018b-4);
- **the book's address** in the commands' messages and in `init`'s template;
- **`daemon status`, `daemon stop`, `daemon restart`, `task show` and `task list` name the stalled tasks** (additive in `--json`).

**The versions sentence.** Check each against the code at the candidate's head:
- `CONFIG_VERSION` 2, `SCHEMA_VERSION` 4, `EVENT_SCHEMA_VERSION`, `ACTION_SCHEMA_VERSION`, `RECORD_VERSION`, the worker's `PROTOCOL_VERSION` and the daemon's frame version 1: unchanged, or say what moved;
- the new fields of `--json`, listed once, additive.

**Going back to 0.14.0, checked with the real 0.14.0 binary** (built from the tag, or `cargo install mimlys --version 0.14.0 --locked` into a directory of its own), as 014e did. Write down what happens:
- **on a store that 0.15 wrote,** with every event, field or word 0.15 writes and 0.14.0 does not know. List them from the code (a diff of the event and field names since `0.14.0`), not from memory;
- **with a configuration `mimlys init` wrote:** does 0.14.0 load it?
- **with a data directory that holds `demo/`,** a demo kept or left by a kill;
- **with a 0.15 daemon running on the store:** the 0.14.0 command's words;
- **for a person who uses `recovery.auto_resume` without a daemon:** what changes back.

## 3. Documents

**Part A.**
- **The book's "Upgrading" page:** a section for 0.15.0, in the shape of 0.14.0's. It says what to read first, what scripts meet, and going back (§2). The README's "Upgrading" pointer, if it has one.
- **Every page a review file of 0.15 names** as waiting for the release: read the review files and list the pages you touched, or say there are none.
- **The threat register's review row for 0.15 is the architect's;** leave it.

**Part B** (only what is true once 0.15.0 is out):
- **the README's release line;**
- **ROADMAP's status line:** 0.15.0 released. Its milestone table says M10 is in 0.15;
- **RFC 018 moves from `accepted/` to `done/`,** since the walk-through completes it. Its Status line says so;
- **the book's getting-started version sentence,** if it names one.

## 4. The gate

**On the branch, under the machine's limit:**
- fmt;
- clippy on Linux, and for macOS and Windows with the C compiler stubbed;
- `cargo test --workspace --all-features --no-fail-fast`, with the signal tests alone;
- the served run (`MIMLYS_TEST_SERVED=1`);
- `cargo deny check`;
- the scripts, including `check-book-blocks.sh`, `check-dco.sh origin/main HEAD` and `check-doc-refs.sh`;
- `mdbook build docs`;
- `cargo publish --workspace --dry-run` **on a clean registry cache**: in Part A at `0.15.0-rc.1`, and again in Part B at `0.15.0`. The demo's sample project and `init`'s template must be inside the crate they are packaged with; say what the dry run packaged for them.

**Then CI on the draft pull request, every job:**
- **the embedded skips:** 0 everywhere but windows-latest's 2;
- **`not served on …`:** against 018b-13's baseline (28, 28, 21, 25);
- **other skips of the served run:** 0, 0, 0, 2;
- **the delegated step's clause lines** on the Ubuntu job;
- **the `verus` job and the `interpreters` workflow;**
- **the release workflow's dry run:** five archives, each smoke test, the floors with their printed values, and `SHA256SUMS`;
- **the Book workflow's dry run:** it runs, since the branch changes `docs/**`.

## 5. The release notes

`release-notes-0.15.0.md`, beside the request, built from the CHANGELOG.

**Read this first:**
- ready-made archives now exist; how to check one before running it; what macOS and Windows show for an unsigned program;
- for scripts: the error kinds that changed;
- `recovery.auto_resume` and a daemon;
- 0.14.0 pins a Wasmtime with two critical advisories, contained by the worker's confinement, as the Security entry says. Upgrade;
- going back to 0.14.0 (§2).

**Install:** the archives, as the Install page says; `cargo install` as the other way.

**What is new:**
- `mimlys demo`;
- `mimlys init`;
- `status`'s first two lines;
- the book at `https://nabbisen.github.io/mimlys/`, with Install, "What mimlys may do to your machine", "When something goes wrong", Uninstalling, Upgrading, and a glossary;
- how to report a vulnerability and how to contribute.

**Changed, if you script mimlys:** the kinds, the new `--json` fields, and the stalled tasks named.

**Platforms:**
- each archive's floor (glibc 2.34, macOS 11, Windows 64-bit with no runtime to install);
- the Intel Mac archive is tested under Rosetta 2 only.

**Known limitations:**
- no paid signing: Gatekeeper and SmartScreen warn;
- the tests that cannot go through a daemon, said once;
- the residuals of the threat register that still stand.

No security advisory, as for 0.10.0 to 0.14.0, unless you think the owner's reason no longer holds. Say so either way, in one line.

## 6. Return

`.git-exclude/review-requests/018f-release-0.15.0/README.md`, with the notes beside it. It holds:
- the branch's head and its commits; Part B as one commit on a branch of its own above A, its pull request a draft;
- the floors step's refusals (§1): each run's id and failing line;
- the CI runs, and the skip and `not served` lines;
- `RELEASE_RUSTC` and the run it was read from;
- the gate's results, and the dry run's tail at each version;
- the CHANGELOG's folds;
- the 0.14.0 checks;
- anything you could not do.

The commands that push to `main`, sign or push a tag, publish a crate, and create, publish or delete a release are not yours. Close your throwaway pull requests and delete their branches when their result is in the request.

## After review: 018f-2

The review of 2026-12-08 (`.git-exclude/reviewed/handoff-018f/README.md`) did three things:
- **landed §1 at `45c1585`** (#301);
- **accepted the research on going back;**
- **landed `serde_json` 1.0.157 at `5bb093f`** (#302, the architect's). Its two advisories were published on 2026-12-07 and turned `main`'s audit red from `1a511ec`. Neither reaches mimlys: both need `serde_json`'s `raw_value` feature, which nothing in the graph turns on. The CHANGELOG's `### Security` now has a second entry, after Wasmtime's.

**The owner authorized `0.15.0-rc.1`,** so Part A is at that version, as §2 says. Base Part A on `main` at `5bb093f` or later. Add these to it.

1. **The floors step says why it fails, for every binary** (the architect's check).
   - **What is wrong:** the step runs under `set -euo pipefail`. Two reads end the step at the line itself, with no message, before the second binary is read:
     - **Linux:** `highest="$(objdump -T "$f" | grep -o … | …)"`, when `grep` finds no `GLIBC_` symbol or `objdump` fails. So the `-z "$highest"` branch, with its message, is never reached;
     - **macOS:** `minimum="$(otool -l "$f" | awk …)"`, when `otool` fails.
   - **Change:** these reads cannot end the step, for example `{ objdump -T "$f" || true; } | { grep -o '…' || true; } | …`. Then each failure is its branch's own line, and both binaries are always read and printed. The Windows branch already reads so (`|| true`).
   - **Shown on the pull request's dry run, each on a throwaway commit, reverted after:**
     - Linux reads an empty file in place of the binary: `FAIL: mimlys: no GLIBC_ symbol found, so the file was not read`, then the same line for `mimlys-worker`;
     - macOS gives `otool` a file that is not Mach-O: the macOS failure line for each binary.

     Give each run's id and its lines.
2. **Going back, in the Upgrading section and the notes,** from the research (`.git-exclude/review-requests/018f-going-back/README.md`).
   - **"Before going back to 0.14.0", three rules,** each with the words a person will see:
     - **a task halted because its profile is no longer in the configuration:** put the profile back, then resume, cancel or delete the task with 0.15. 0.14.0 reads such a task but refuses to act on it;
     - **a daemon running:** stop it with 0.15's `daemon stop`, which names a stalled task. 0.14.0's does not;
     - **`recovery.auto_resume = true` with no daemon:** set it `false`. Otherwise 0.14.0 resumes a recovered task that nothing drives, and every later start fails with `conflict`.
   - **Also say:**
     - a configuration `mimlys init` wrote loads in 0.14.0;
     - `demo/` in the data directory is ignored by 0.14.0, and you remove it by hand when you want the space.
3. **Case 4 again, with real versions:** a 0.14.0 command against a daemon of Part A's `0.15.0-rc.1`, with no seam. Give the words of `status`, a writer, `daemon stop` and `daemon restart`. One run on Linux is enough.

**Return:** the candidate's request, `.git-exclude/review-requests/018f-release-0.15.0/README.md` (§6), with these in it.

## After review: 018f-3

The review of 2026-12-08 (`.git-exclude/reviewed/handoff-018f/README.md`, "Part A") landed Part A with 018f-2 at `835807a` (#303). `main` is at `0.15.0-rc.1`.

**What comes next:**
- the owner signs `0.15.0-rc.1` on `835807a`, once `main`'s CI on it is green;
- the architect checks the tag's run and its draft, which is marked pre-release;
- the walk-through installs from that draft.

**Prepare Part B now,** as a draft pull request from `main`: one commit, or two if item 1 is kept apart. Rebase it on any fix the walk-through brings (018f-4 onward).

1. **The macOS floor says when the file was not read.**
   - **Today:** a binary in which no minimum is found prints `FAIL: mimlys asks for macOS ?, not 11.0`, which reads as a wrong minimum.
   - **Change:** an empty `minimum` gets a line of its own, `FAIL: <bin>: no minimum macOS version found, so the file was not read`, as Linux and Windows have. The `asks for macOS …, not 11.0` line stays for a minimum that is read and differs.
   - **Show it once** on a throwaway pull request, as in 018f-2.
2. **The Book entry's tag** under "Changed" still says "**words, and the commands' address for the book**". The entry beside it says rightly that the commands' messages name a page, not an address. Make the tag "**words, and the book's address**".

   (The handoff's "the book's address in the commands' messages" was loose wording: RFC 018's 018d row meant `init`'s template, which you found.)
3. **Part B as §2 and §3 say:**
   - every crate `0.15.0`;
   - `## [0.15.0] - <date of the green run>`;
   - the README's release line;
   - ROADMAP's status line, with M10 in 0.15;
   - RFC 018 to `done/`, with its Status line;
   - the getting-started version sentence, if there is one;
   - `RELEASE_RUSTC` checked against Part B's own green run (set again if the compiler moved);
   - `cargo publish --workspace --dry-run` at `0.15.0` on a clean registry cache.
4. **The release notes:** correct them for anything Part B or the walk-through changes. They already describe `0.15.0`.

**Not yours:** the threat register's review row for 0.15, which the architect writes with the release.

**Return:** `.git-exclude/review-requests/018f-3-part-b/README.md`. It holds:
- the pull request and its head;
- the throwaway's run and line;
- CI and the dry runs;
- the publish dry run's tail.

## After review: 018f-4 (before Part B lands)

The review of 2026-12-08 (`.git-exclude/reviewed/handoff-018f/README.md`, "Part B") accepted Part B as prepared (#307, `35570a1`). It stays a draft until the walk-through is done.

**`0.15.0-rc.1` is signed on `835807a` and pushed.** The release workflow's tag path is running on it.

**One defect first:** the Windows failure your lead read, in the first attempt of run 48016181784. External design §19.5 is amended ("A holder that cannot be told is not taken for something else").

1. **A start that cannot tell who holds the store fails instead of waiting.**
   - **The failure:** `req_cli_008_a_start_waits_while_a_daemon_holds_the_store_without_answering` failed with `conflict`, `holder_pid` 5040, where the test's holder is a registered daemon that releases the store after 2 s.
   - **Which line returned it** (read in the code):
     - the error is the spawned daemon's own refusal, which has `holder_pid`, so `lost_the_store` was true and `start_with` did not return at `command.rs:540`;
     - it returned at `command.rs:577-578`, where `Held::Other(_) | Held::Unknown` fails the start with that refusal.
   - **Two readings reach that line, and neither knows the holder is no daemon:**
     - **`Held::Unknown`:** the lock could not be tested (`lock_state`'s `TryLockError::Error`). It is acted on at once, with no confirmation;
     - **`Held::Other` from a holder that could not be identified:** `is_daemon` is `daemons().is_ok_and(…)`, and `daemons()` is bounded by LIM-O11. So a registry scan that errs or runs out of time on a loaded runner names no daemon. `read_holder` that fails gives `Other(None)` the same way. After `CONFIRM` (200 ms) of such readings, the start fails.

     Find which of the two it was, or say that you cannot. Then fix both.
   - **Change** (§19.5, amended):
     - `holder::judge` and `who_holds` tell **"read, and no daemon"** (`Other`) from **"could not tell"** (`Unknown`). A registry or a holder's record that cannot be read in time is `Unknown`;
     - `start_with` waits on `Unknown` within LIM-O23, as it waits for `Held::Daemon`. Past LIM-O23 its failure says what could not be told;
     - `Other`, read and confirmed, still fails at once (`req_cli_008_a_start_beside_an_embedded_command_fails_naming_it` stays as it is);
     - `stop_unanswered` (`command.rs:1198`) no longer reads `Unknown` as `None`, "no daemon runs". It says that whether a daemon holds the store could not be told, and what to run.

     Check every other caller of `who_holds`, `is_daemon` and `Confirm` for the same reading, and list them.
   - **Tests, by state, with a debug-only seam:**
     - the lock test gives `Unknown` for a time;
     - the registry scan fails for a time.

     A start through either, beside a registered holder that then releases, starts a daemon and exits 0. A `daemon stop` through `Unknown` does not say that no daemon runs.
   - **Mutations:**
     - `Unknown` acted on as `Other` again;
     - a registry that cannot be read named no daemon again.

     Say which test kills each.
   - **Stability:**
     - run the failed test 30 times on `windows-latest`, on a throwaway pull request, and give the count;
     - look in `main`'s and the pull requests' CI history since 018g-3 for earlier failures of this test, and say what you find.
   - **The CHANGELOG:** a line in the existing 018g-3 entry under "Fixed", if this changes what a user sees. Nothing of 0.14.0 is involved; the wait itself is new in 0.15.
2. **Then rebase Part B (#307) on it.** Its CI must be green without a re-run, or say why it is not.

**Return:** `.git-exclude/review-requests/018f-4-an-untold-holder/README.md`.

## After review: 018f-5 (before Part B lands)

The review of 2026-12-09 (`.git-exclude/reviewed/handoff-018f/README.md`, "018f-4") landed 018f-4 at `211c957` (#309).
- **Its diagnosis is the one that counts:** `Held(None)`, a held lock whose holder's record was already gone, on a holder on its way out. It was read on the unfixed code, 1 failure in 30.
- **The fix is the test of that state itself,** killed by M6, and by the architect's own mutation (`Confirm::look` keeping `read_since` on `Unknown`, killed by `ed_19_5_a_store_is_another_s_only_once_it_has_stayed_so`).

The lead put three questions to the architect. The answers are yes, and so is a fourth point found in the review. External design §19.5 is amended: "A holder that cannot be told is not taken for something else" now names every reader, and a new bullet, "A holder's record goes in the instant its lock does", gives item 1.

1. **The holder's record goes after the database closes, also when a `Store` is dropped.**
   - **Today:** `release_the_lock` closes the database, removes `mimlys.holder`, then unlocks. `Drop for Store` removes the record first, and the database closes after, when the field drops. A WAL checkpoint can make that close long, and the Windows failure was that window.
   - **Change:** `drop` does what `release_the_lock` does, in its order, when the store was not released: close, remove the record, unlock. Share the code rather than copy it.
   - **Test, by state:**
     - **the order:** while a dropped store's database is closing, its record is still there. Use a seam that holds the close, debug builds only, or show the order another way you can name;
     - **REQ-PERS-013's rule holds:** a new holder's record is never removed.
2. **`lock_state` claims `Free` only when the lock file is absent.**
   - **Today:** `mimlys_persist::lock_state` (`reader.rs:141`) returns `Free` when `mimlys.lock` cannot be opened, for any reason.
   - **Change:** `NotFound` is `Free`; any other failure is `Unknown`, which a caller reads as "cannot tell".
   - **Check every caller of `lock_state` and `probe_lock`,** and say in the request what each does with `Unknown` now, and that none of them goes on from it as from `Free`. On `211c957` they are: `mimlys-persist/src/reader.rs:80`; `mimlys/src/app.rs:697`; `app/read.rs:142` and `:154`; `commands/events.rs:64`; `daemon/holder.rs:103`; `daemon/command.rs:322`, `:637` and `:1118`; `daemon/connect.rs:451`.
   - **Test:** a lock file that exists and cannot be opened (Unix: mode 000, as a user that is not root; Windows: a file opened with no sharing) reads `Unknown`, not `Free`.
3. **A command that meets an ending daemon waits on "cannot tell" as it waits for a daemon.**
   - **Today:** `waits` (`command.rs:135`, used by `find_past_an_ending_one`) and `Failing::look_again` take `Held::Unknown` for "no daemon". A command beside a holder on its way out then goes on without one, and meets the store's lock (`conflict`), where it would have waited for a daemon.
   - **Change:**
     - in both, `Unknown` is waited on as `Daemon` is, within the same bound (LIM-O23, `stop_wait_limit`);
     - past the bound, what the command found is said, as now;
     - `Other`, read and confirmed, is still "no daemon".
   - **Test:** through `MIMLYS_PRETEND_LOCK_UNTESTED_MS`, a command beside an ending daemon waits and then runs; `waits` is tested by state for each `Held`.
4. **A stop waits on "cannot tell" before it says so** (found in this review).
   - **Today:** `stop_wait::first_holder` confirms `Unknown` after `CONFIRM` (200 ms), and the stop then fails "could not be told". A daemon whose end outlasts 200 ms, the very case of 018f-4, would make `daemon stop` fail where it should report the store free a moment later.
   - **Change:** the stop waits on `Unknown` within its own bound (`stop_wait_limit`), as for a daemon that holds the store without answering. Only past that bound does it say what could not be told.
   - **Test:** with `MIMLYS_PRETEND_LOCK_UNTESTED_MS` below the bound, `daemon stop` ends with the store free and says that no daemon runs. With it above the bound (shorten the bound with `MIMLYS_DAEMON_STOP_WAIT_MS`), it says what could not be told. The present test keeps its meaning.

**Mutations, each with the test that kills it:**
- `drop` removing the record first again;
- `lock_state` `Free` on any open failure again;
- `waits` or `look_again` taking `Unknown` for no daemon again;
- `first_holder` acting on `Unknown` at `CONFIRM` again.

**The CHANGELOG:** under "Fixed", extend the two entries that name 018f-4 and 018g-3 ("a command that met a daemon as it ended…" and "`daemon stop` could report the daemon stopped…") with what a user sees: a command beside a daemon that is ending waits, and `daemon stop` does not fail while a daemon ends slowly. Nothing of 0.14.0 is involved.

**Then rebase Part B (#307) on it.** Its CI must be green, and a re-run is said and explained.

**The yanked `serde` (the lead's note of 2026-12-13).** `serde`, `serde_core` and `serde_derive` 1.0.229 are yanked, which failed the dependency audit on every branch. The architect moved `Cargo.lock` to 1.0.230 in its own change, landed at `eeae602` (#314), with its CHANGELOG line. Rebase #311 and #307 on `eeae602`, and keep its `Cargo.lock` lines. The audit is then expected green; it is no longer a known failure.

**Return:** `.git-exclude/review-requests/018f-5-untold-everywhere/README.md`.

## After review: 018f-6 (the walk-through's entries; before Part B lands)

The walk-through (RFC 018 decision 10, amended at `3083ac5`) was done by the architect on 2026-12-13 and 14: Linux in full, in a clean Ubuntu 24.04 container, with a real model (Qwen2.5-7B-Instruct Q4_K_M on `llama-server`); macOS and Windows by reading. Its entries are in `.git-exclude/reviewed/walkthrough-0.15.0-rc.1/README.md`, "Entries". Each becomes one of the items below. All of them are on `main` as on the rc.

1. **The model's file is named as its publisher names it** (S1, N1).
   - **Today:** Getting started §5 and Configuration (`reference/configuration.md`, the blocks at about lines 186, 233, 238, 418, 430 and 501) name `Qwen2.5-7B-Instruct-Q4_K_M.gguf` and `Qwen2.5-14B-Instruct-Q4_K_M.gguf`, files the publisher's listing does not have. The listing has `qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf` and `-00002-of-00002.gguf` (Hugging Face's API, 2026-12-14). Check the 14B parts the same way.
   - **Change:**
     - the pages say which files to download, and that the parts go side by side in one folder;
     - the `llama-server` lines name the first part;
     - a `model =` that names what `llama-server` serves uses the name the engine lists. `mimlys init` wrote `qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf` in the walk. Or the page says that `model` is the name the engine lists, and that `init` fills it in;
     - **Ollama's Modelfile (`FROM`):** find out whether `ollama create` takes a split file, and say what you ran. If it does not, the page says what to do instead. Do not write a step that nobody ran.
2. **The refusal of an overlapping scope says who holds it, in what state, and the way on** (S2; external design §5.4, amended).
   - **Today:** `error (conflict): conflict: task <id> is active on an overlapping scope`, for a task that was `paused`. The kind is said twice, "active" is not the task's state, and no way on is named.
   - **Change:**
     - name the holding task and its state in words;
     - name the ways on for that state: `task resume` for a paused task; what `task show` says for one that waits for you; `task cancel` for any;
     - keep the fork case's words;
     - say the kind once. Check every `RuntimeError` variant rendered through `error_line` for the same doubling, and fix it where the doubling is made, not at each message.
   - **`--json`:** unchanged except the message. `detail.with` stays.
   - **Test by state:** paused, waiting for you, running, halted. One test drives the binary: a task whose `run` was cut off (paused), then a `run` on the same folder.
   - **The book:** "When something goes wrong" gets an entry with the new words.
3. **`promote`'s last line names the task** (S3). `messages::promoted` writes `mimlys rollback <task> --promotion <id>` with `<task>` left as a placeholder. Fill in the task's id. Test it.
4. **Getting started §6 says that the model may ask a question** (N2). In the walk, Qwen 7B asked for the test file's path before it acted, in both runs. Say the following, in a sentence or two:
   - **the question:** a question shows as "Question from the model"; you type your answer and press Enter;
   - **avoiding it:** a goal that names the file avoids it.
   
   Do not change the measured goal's words elsewhere.
5. **Install, Linux: how to put `~/.local/bin` on `PATH`** (N3). One line for bash (`~/.bashrc`), one for zsh (`~/.zshrc`). Also say that on many distributions `~/.profile` adds the folder at the next login.
6. **The release notes state the walk's limit:** "The path from install to a first task was walked by the project on Linux, with a real model. On macOS and Windows it was read against the program. The system's warning for a program downloaded in a browser was not seen on a real machine."
7. **The CHANGELOG:** one line under "Fixed" each for items 2 and 3. The pages need none of their own; 0.15's book entry already covers them.

**Mutations, each with the test that kills it:**
- the kind said twice again;
- the holding task's state left out;
- `<task>` left in `promote`'s line.

**Then rebase Part B (#307) on it.** Its CI must be green, and a re-run is said and explained.

**Return:** `.git-exclude/review-requests/018f-6-the-walk/README.md`.
