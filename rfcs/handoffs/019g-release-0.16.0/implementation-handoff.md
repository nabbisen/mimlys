# Handoff 019g: the refresh, the candidate, release 0.16.0

**Status (2026-12-26):** complete. Part A (#338, with 019g-2 to 019g-4) landed at `c084e17` and Part B (#340) at `6046658` on 2026-12-24; 019g-5 (#341, Clippy of Rust 1.101.0) at `86d0deb` on 2026-12-26; released as 0.16.0 on 2026-12-26 (review `.git-exclude/reviewed/handoff-019g/README.md`).
**RFC.** 019, decision 9, with Amendment 3 (the refresh, measured); 1.0 condition 3.
**Spec.** REQ-ARCH-007 (amended: Wasmtime on its long-term-support line); external design §22.1 (the release) and §22.6 (the policy); `docs/src/maintainers/contract.md`.
**For.** The agent. Open one draft PR from `main` (Part A), with one commit per item. Part B is one commit on a branch of its own above A, its own draft PR.
**Model.** Handoff 018f (0.15.0), with three differences:
- **No pre-release tag.** The release workflow is unchanged since 0.15.0, whose tag path ran in full (the signed tag, the attestations, the draft). A `0.16.0-rc.1` would test nothing new. So the candidate is at `0.16.0` from the start, and Part B is only what is true once 0.16.0 is out.
- **The walk installs from a dry run's archives,** not from a draft (§6).
- **The contract is declared frozen** with the release (Part B).

**The machine's limit:** the handoffs' common rule, `nice -n 40`, `taskset`, and the thermal guard. Read the temperature in its own command, right before each build.

## How the release goes (for the order; the steps after A are not yours)

1. **Part A** is reviewed. The release workflow's dry run runs on its head (§6), and the architect walks the candidate from those archives, within their three days.
2. **The walk's entries** come to you as follow-ups 019g-N, on Part A before it lands.
3. **Part A lands** on `main`. Then Part B is reviewed and lands.
4. **The owner gives the Go;** the signed tag `0.16.0` is pushed; the architect checks the draft (the archives, the attestations, the floors), publishes it and the six crates.

## 1. The refresh (RFC 019 decision 9, Amendment 3)

1. **`cargo update`, in full.** At `53ee42f` it moved 106 locked packages within their ranges. List what moved in the request, as `cargo update` printed it.
2. **Wasmtime on its long-term-support line: `wasmtime` and `wasmtime-wasi` at `=48.0.12`,** or the newest 48.0.x at the time.
   - At `53ee42f`, `mimlys-exec` type-checked against 48.0.12 with no change to the code. Run everything (§5), not only a check: the sandbox's tests are what say that the engine behaves the same.
   - **Name the advisories fixed and the features lost or gained** between 50.0.5 and 48.0.12 (REQ-ARCH-007). Read the 48.0.x release notes and RustSec for both lines. Say whether any fix in 50.0.x is not in 48.0.12; if one is, stop and say so in the request before going on.
   - **The test that ties `status`'s engine version to the pin** must hold with the new pin (threat register, 0.11.1's row). Say its name.
   - **Code or comments that name 50** (`grep -rn '50\.0' crates docs`): correct each, or say why it stays.
3. **rmcp at `=3.17.0`,** or the newest 3.x at the time, with default features off as today.
   - chrono leaves the graph: `cargo tree -i chrono --target all` finds no package. Give its output.
   - **Remove** `deny.toml`'s ignore of RUSTSEC-2026-0543, and the threat register's residual row on chrono (the row that begins "`chrono` is unmaintained").
   - **Name the advisories fixed and the features gained** between 3.9.0 and the new pin (REQ-ARCH-007). Check that every feature mimlys turns on still exists under that name.
4. **The newer majors stay** (Amendment 3, decided 3): base64, cap-std, generic-array, reqwest, rusqlite, similar, toml, windows-sys.
   - **In the request, one row for each:** the version in `Cargo.lock`; the newest; the date of the last release of the line we use; any open advisory against it.
   - **If a line we use has an open advisory,** stop and say so in the request before going on. Do not take the major on your own.
5. **`cargo deny check` is green with no ignore.** Give its tail.

## 2. The in-process deadline test times the run, not the compile

From `main`'s CI on `6549581` (run 51270727048, the job "minimum Rust version"): `m2_deadline_interrupts_the_interpreter_in_process` failed on opt level speed with "the guest did not return within 20 s (deadline 500 ms)". The binary passed unchanged on the next three runs. On that runner every m2 test ran about six times slower, and the test's 20 s bound starts before the thread compiles the interpreter at opt level speed.

- **Change:** the thread signals once `compile` is done. The 20 s bound for the run starts from that signal. The compile gets a bound of its own, generous (say 300 s), whose failure says that the compile, not the guest, ran long.
- **Keep what the test proves:** a guest that never returns still fails the test, and never hangs it.
- **Mutation:** the interrupt never armed (`sb.interrupt` given a deadline far past the bound). The test must fail with the run's message, not the compile's.

## 3. The decisions re-read, and the book's pages

RFC 019 decision 9: "Before the candidate, the decisions here are re-read one by one against what was delivered, and so are the book's pages."

- **The decisions:** a table in the request, `rfcs/accepted/019-the-contract-kept.md`, one row per bullet of decisions 1 to 10 and of Amendments 1 to 3, and of the Compatibility section.
  - **Each row says** where the bullet is delivered (the handoff, the commit on `main`, a test's name or a page's section), or that it is not, and how what was delivered differs.
  - A difference is not fixed in this PR unless it is a page's wording. List it, and the architect decides.
- **The book:** every page under `docs/src/`, the maintainers' pages excepted, read against the candidate's behaviour.
  - Fix in Part A what is untrue, missing or stale, one commit per page.
  - List the pages you read and found right, so that the request shows every page was read.
- The architect re-reads both independently. Your table is evidence, not the verdict.

## 4. Versions, the pins, the CHANGELOG

**Versions.** `[workspace.package]`'s version and the five internal `=` pins in `[workspace.dependencies]` move to `0.16.0` **together, in one commit,** with `Cargo.lock` agreeing (019f: a version moved alone fails `cargo metadata`).
- **The tag must equal the workspace version** at its commit (`scripts/verify-release-tag.sh`).
- Check that nothing reads the version as three numbers only. `--version`, `status`, the probe's report, the daemon's greeting and the MCP client's name carry it.

**`RELEASE_RUSTC`.** The `rustc` of this branch's green CI run, as the workflow's comment says. Give the run's id and the line of its log that names the release. If it is unchanged, say so.

**The section.** It stays `## [Unreleased]` in Part A, and becomes `## [0.16.0] - <date of the green run>` in Part B.

**It describes 0.16.0 against 0.15.0, not the history of the branch.**
- **Fold entries this release corrected within itself into one,** so that a reader learns the final behaviour once. For example: 019f-2's correction of three entries; 019a-3's additions to 019a; 019e-2 and 019e-3's additions to 019e.
- **Handoff numbers stay as references.** No behaviour is dropped. List in the request what you folded into what.

**`### Security` leads.**
- **The engine:** Wasmtime 48.0.x, the long-term-support line, where 0.15.0 had 50.0.4. Say that 50 left security support on 2026-12-21, that 48 is supported to 2028-08, and that `status` now shows the lower number for that reason. Name any advisory the move closes (§1).
  - **Today's entry for 50.0.5 folds into it.** It names three advisories of 2026-12-18 (RUSTSEC-2026-0691 to -0693), none of which reached mimlys. Say for each whether 48.0.12 carries its fix, and keep the sentence that says why none reached mimlys.
- **rmcp and chrono:** the move, the advisories it closes if any, and that the unmaintained chrono is gone.
- **What 0.16 fixes:** say whether any fix closes a vulnerability of 0.15.0, from the review files of 0.16 (`handoff-019a` to `handoff-019f`, `handoff-019h`; not `audit-*` or `scope-*`). If none does, say so in one sentence, and do not invent one. One transition, one write (019a) is a defect of integrity: say which you judge it.

**"Changed" leads with what an upgrading user meets first:**
- the two removals (`config_version = 1`, refused with the conversion named; `status --json`'s `backend`);
- for scripts: a second stop signal under `--json` writes a document of kind `interrupted`;
- for Rust programs: every public item hidden, the exact pins (one line that points to the policy);
- the engine's version (Security has the entry; this is one line that points to it).

**The versions sentence.** Check each against the code at the candidate's head: `CONFIG_VERSION`, `SCHEMA_VERSION`, `EVENT_SCHEMA_VERSION` (two events added), `ACTION_SCHEMA_VERSION`, `DECISION_SCHEMA_VERSION`, `RECORD_VERSION`, the worker's `PROTOCOL_VERSION`, the daemon's frame and hello. `contract.md`'s test holds the page to the code; the sentence must agree with the page.

**Going back to 0.15.0, checked with the real 0.15.0 binary** (`cargo install mimlys --version 0.15.0 --locked --root <a directory of its own>`), as 018f did. Write down what happens:
- **on a store that 0.16 wrote,** with every event, field or word 0.16 writes and 0.15.0 does not know. List them from the code (a diff of the event and field names since `0.15.0`), not from memory. At least `task.model_changed`, `question.withdrawn`, the question status `withdrawn` and the approval reason `task_cancelled`;
- **with a configuration of `config_version = 2`** that `mimlys init` of 0.16 wrote;
- **with a 0.16 daemon running on the store:** the 0.15.0 command's words, for `status`, a writer, `approve` (0.16's daemon reads `approval_id`; 0.15.0 sends none), `daemon stop` and `daemon restart`;
- **a task an older release left without its starting snapshot:** what 0.15.0 says of it again.

## 5. Documents

**Part A:**
- **The book's "Upgrading" page:** a section for 0.16.0, in the shape of 0.15.0's. It says what to read first, what scripts meet (the removals, `interrupted`, the hidden Rust items), and going back (§4). Also the README's "Upgrading" pointer, if it has one.
- **Every page a review file of 0.16 names** as waiting for the release: read the review files and list the pages you touched, or say there are none.
- **The threat register's review row for 0.16 is the architect's;** leave it. The chrono residual's removal is yours (§1).

**Part B** (only what is true once 0.16.0 is out):
- **`contract.md`, after its first paragraph:** "**Frozen at 0.16.0.** 1.0.0 follows with no change to any part this page covers. A defect found before 1.0.0 is fixed in 0.16.x; a fix that must change a covered part is announced there, and 1.0.0 waits for it." (RFC 019 decision 9.)
- **The CHANGELOG's 0.16.0 section** opens with the same freeze, in one sentence, with a link to the page;
- **the README's release line;**
- **ROADMAP's status line:** 0.16.0 released, the contract frozen. Its milestone table says M11 is in 0.16;
- **RFC 019 moves from `accepted/` to `done/`,** since the walk completes it. Its Status line says so, and the links to it are corrected (`scripts/check-doc-refs.sh`);
- **the book's getting-started version sentence,** if it names one.

## 6. The gate, CI, and the dry run for the walk

**On the branch, under the machine's limit:**
- fmt;
- clippy on Linux, and for macOS and Windows with the C compiler stubbed;
- `cargo test --workspace --all-features --no-fail-fast`, with the signal tests alone;
- the served run (`MIMLYS_TEST_SERVED=1`);
- `cargo deny check`;
- the scripts: `check-book-blocks.sh`, `check-hidden.sh` and its test, `check-dco.sh origin/main HEAD`, `check-doc-refs.sh`, `check-rfcs.sh`;
- `mdbook build docs`;
- `cargo publish --workspace --dry-run` **on a clean registry cache,** at `0.16.0`, in Part A and again in Part B. Say what it packaged for the demo's sample project and `init`'s template.

**Then CI on the draft PR, every job:**
- **the embedded skips:** 0 everywhere but windows-latest's 2;
- **`not served on …`:** 28, 28, 21, 25;
- **other skips of the served run:** 0, 0, 0, 2;
- the Rosetta and minimum Rust version lines, 0;
- **the model jobs** on three platforms, and the book's tested blocks;
- the `verus` job and the `interpreters` workflow.

**The release workflow's dry run on Part A's head.** The refresh changes what the archives are built from, so the floors step (glibc 2.34, macOS 11, no Windows runtime) must run on it. The dry run runs only on a PR that changes the workflow or its scripts.
- If Part A changes `RELEASE_RUSTC`, its own PR runs it.
- If not, open a throwaway PR at Part A's head that changes only a comment in `.github/workflows/release.yml`.
- Give the run's id, the five archives, each smoke test, the floors' printed values and `SHA256SUMS`.
- **Tell the architect when it is green:** its archives are kept three days, and the walk installs from them. A rebase of Part A runs it again.
- Close the throwaway PR once the walk is done, and delete its branch.

macOS jobs that get no runner (the annotation "not acquired by Runner of type hosted") are the architect's to re-run; say which.

## 7. The release notes

`release-notes-0.16.0.md`, beside the request, built from the CHANGELOG.

**Read this first:**
- **the contract is frozen:** 1.0.0 follows with no change to it; what that means for a script (the policy, external design §22.6, and `contract.md`);
- **for scripts:** the two removals, and the kind `interrupted`;
- **for Rust programs:** the crates are the program's parts, not a library;
- **the engine:** Wasmtime 48.0.x, the long-term-support line, and why `status` shows a lower number. 0.15.0 pins an engine that no longer receives security fixes: upgrade;
- going back to 0.15.0 (§4).

**Install:** the archives, as the Install page says; `cargo install` as the other way.

**What is new:**
- every command shown working in the book, run by CI on both shell families;
- a real model run on CI on three platforms, through llama.cpp and Ollama;
- the contract's page;
- a decision names what it answers (`--approval`, `--plan`);
- a model change told to whoever follows.

**Fixed:** one transition, one write; a creation whole or absent; the stop signal's words.

**Known limitations:** as for 0.15.0 (no paid signing; the tests that cannot go through a daemon; the threat register's residuals), and the walk's limit, which the architect gives you after the walk.

No security advisory, as for 0.10.0 to 0.15.0, unless you think the owner's reason no longer holds. Say so either way, in one line.

## 8. Return

`.git-exclude/review-requests/019g-release-0.16.0/README.md`, with the notes beside it. It holds:
- the branches' heads and their commits; both PRs, drafts;
- §1's lists: what `cargo update` moved, the advisories and features of both pins, the majors' table, `cargo tree -i chrono`, `cargo deny check`'s tail;
- §2's mutation and the test that kills it;
- §3's table and the pages read;
- the CHANGELOG's folds, and the going-back checks;
- the gate's results, and the publish dry run's tail at `0.16.0`;
- the CI runs, with the skip and `not served` lines; the release dry run's id and floors;
- `RELEASE_RUSTC` and the run it was read from;
- anything you could not do.

The commands that push to `main`, sign or push a tag, publish a crate, and create, publish or delete a release are not yours. Close your throwaway PRs and delete their branches when their result is in the request.

## After review: 019g-2 (on Part A, before it lands)

The review of 2026-12-24 (`.git-exclude/reviewed/handoff-019g/README.md`) found Part A (#338, `013c462`) and Part B (#340, `5eec9df`) sound, and answered the request's questions there. The walk of the candidate is the architect's and runs from Part A's head now. Its entries, if any, come as 019g-3. One item first.

1. **The race fix of `013c462` gets a test that fails every time its rule is removed.**
   - **Why:** today the only test that catches the race, `m5_cancellation_deadline_death_and_restarts`, fails in about one run of three under contention and one of thirty on a quiet machine (your measurement). A regression would pass CI most of the time.
   - **Tests by state, in `mimlys-mcp`, with no timing in them:**
     - a live `Connection` (the crate's test server) whose SDK still says open reads `is_closed() == true` once a request has come back as `TransportClosed`;
     - another `ServiceError` (a timeout, a protocol error) leaves it open;
     - **each of the three places that call `note_closed`** (a listing page, a call's send, a call's response) marks the connection when its request fails as `TransportClosed`. If one place cannot be driven to that error without timing, use a seam that makes the SDK's request fail so (debug builds only, as the crate's other seams), or say which place you could not reach and why.
   - **Mutations, each with the test that kills it:**
     - the first line of `is_closed` removed;
     - each of the three `note_closed` calls removed, one at a time;
     - `note_closed` marking on any error.
   - Keep `m5_cancellation_deadline_death_and_restarts` as it is.
2. **The request where the owner relays it.** Put the request's files at `.git-exclude/review-requests/019g-release-0.16.0/` of the main checkout too, as for 019f, and fill its two placeholders (`@PARTBCI@`, `@LEADCHECK@`).
3. **Rebase Part A on `main`'s tip** (this review's commit), **then Part B (#340) on Part A's new head.** CI must be green on both; a re-run of a macOS job that got no runner is the architect's.

**Not yours, and decided in the review:** the date in `## [0.16.0]` (set at the release, by the architect); Q1's two fuel fixes of Wasmtime 50.0.0 (a residual in the threat register's 0.16 row, the architect's; nothing in the release notes); the commit `013c462` stays its own commit.

**Return:** `.git-exclude/review-requests/019g-2-the-race-held/README.md`.

## After the walk: 019g-3 (on Part A, with 019g-2, before it lands)

The architect walked the candidate on 2026-12-24 (`.git-exclude/reviewed/walkthrough-0.16.0/README.md`): Linux in full, from Part A's head `013c462`, with a real model. No stumble; one entry. CI found one more defect, in a test script. Both go on Part A, with 019g-2.

1. **Getting started §6 says that a first task may show no card** (the walk's N1).
   - **Today:** the demo's text says "every write your own tasks ask for is shown the same way", and §6 says that the task "stops at a write with the card you saw in the demo, when your profile asks before writes". The profile that `init` writes asks before no tool (`approval_tools = []`), so the walk's first task wrote to its private workspace with no card. The reader learns why only from Configuration.
   - **Change, in a sentence or two of §6:**
     - with the configuration `init` writes, a write to the private workspace asks nothing: `promote` is where you are asked, before anything reaches your project;
     - to be asked before each write, name the tools in the profile's `approval_tools`, with a link to Configuration.
   - **The demo's sentence (§4)** says "every write a task asks you about is shown the same way", or words of the same truth.
   - No CHANGELOG line: 0.16's book entry covers it.
2. **`scripts/test-model-pins.sh`, line 56: a check that fails when the pipe races.**
   - **Seen:** Part B's run 51376740153, the job "the model job (macos-latest, ollama)", step "the pins script refuses what it says": `FAIL: a file in place was not used`. Part A's run passed the same job on the same scripts.
   - **Why:** the script runs under `set -uo pipefail`, and the line pipes `model-pins.sh get … 2>&1` into `grep -q`. `grep -q` exits at the matched line (`in place and verified`). `model-pins.sh` then prints the file's path (`printf '%s\n' "$final"`, line 148), gets SIGPIPE if `grep` is gone, and exits 141. `pipefail` makes the condition false, though the line was found. It is a race of the test, there since 019d-2 (`3aa4bff`), not a defect of the pins script.
   - **Change:** capture the output, then match it, for example `out="$("$script" get "$pins" model "$d" 2>&1)"` and then `grep -q … <<< "$out"`. Check the script's other pipes into `grep -q` for a producer that writes after the match, and say what you found. The architect found only this one, in `scripts/*.sh`.
   - **Shown:** run the test 200 times in a loop on Linux, and give the count.

**Return:** in 019g-2's request (`.git-exclude/review-requests/019g-2-the-race-held/README.md`), as its items 4 and 5.

## After review of 019g-2 and 019g-3: 019g-4 (on Part A, before it lands)

The review of 2026-12-24 (`.git-exclude/reviewed/handoff-019g/README.md`, section "019g-2 and 019g-3") found the race tests, the pins test and Getting started sound, and answered the request's questions there. Two lines first.

1. **The `check` job's limit is 90 minutes, as the Rosetta job's** (`.github/workflows/ci.yml`, `timeout-minutes: 60` of the job `check`).
   - **Why:** Part A's run 51505544387 lost `check (windows-latest)` at its limit, though every one of its steps had passed and its skip lines had been printed (at the baselines): the runner cancelled it while `Swatinem/rust-cache` was saving the cache. A change of `Cargo.lock` restores the cache only by its restore key, so the build compiles the changed crates again: 15 minutes on Windows in that run, against 3 with the full cache. The tests then take 38 to 40, and the cache's save 2. The same will happen on `main`'s first run after Part A lands, and a save cut short leaves the next run without the cache too.
   - **Measured:** of the 31 `check (windows-latest)` jobs from 2026-12-21 to 2026-12-24, those with the full cache took 37 to 47 minutes; those of Part A and Part B, after their change of `Cargo.lock`, took 50 to 60.
   - **Change:** `timeout-minutes: 90`, with a comment of a line or two saying why (a change of `Cargo.lock` builds the changed crates again; a hang is bounded by each test's own deadline long before). Nothing else of the job.
2. **Getting started §6: one word.** The sentence now reads "mimlys copies the project (…) into a private workspace, prints each event as it happens." Make it "…into a private workspace **and** prints each event as it happens." No CHANGELOG line.

**Not changed, and why:**
- `scripts/model-engine.sh:180` (`curl … | grep -q 'model-job-small:latest'`): it cannot race. Ollama's answer is one line of JSON, and `grep` matches a line only once it has the line's end, so it has read curl's last byte before it can leave.
- `Site` stays public in a build without `test-server` (019g-2's request, Q3): it is hidden, holds no capability, and three `cfg` attributes at the call sites would make the production code harder to read for nothing.

**Rebase Part A on `main`'s tip first** (this review's commit), so that it lands as a fast-forward, then Part B on Part A's new head.

**Gate:** `cargo fmt`, `scripts/check-doc-refs.sh`, `mdbook build docs`; CI green on Part A and on Part B rebased on it (the architect re-runs a job that got no runner).

**Return:** `.git-exclude/review-requests/019g-4-the-limit-and-a-word/README.md`.

## After the landing: 019g-5 (before the tag)

Part A (#338) and Part B (#340) landed on `main` on 2026-12-24 (`c084e17`, `6046658`). `main`'s CI on both is red, though nothing of the code changed: **Rust 1.101.0 came out, and the `check` job installs the latest stable.** Its Clippy has a lint that 1.100 did not raise. The tag waits for a green `main`.

1. **The workspace is Clippy-clean on Rust 1.101.0.**
   - **Seen:** in runs 51607086247 and 51607128860, `check` on ubuntu-latest, ubuntu-24.04-arm and windows-latest fails at `cargo clippy --workspace --all-targets --all-features -- -D warnings` with `clippy::unnecessary_lazy_evaluations`, at `crates/mimlys-core/src/spi.rs:1102`: `(den > 0).then(|| num as f64 / den as f64)`, "use `then_some` instead". Clippy stops at the first crate that fails, so **the other crates have not been checked by 1.101 yet; there may be more.**
   - **Change:** take Clippy's suggestion where it keeps the behaviour. At line 1102 it does: a float division by zero is no panic, and its value is thrown away when `den` is 0. **Line 1105 is not the same:** `(self.steps > 0).then(|| self.chars / self.steps)` is an integer division, which panics on zero, so it must stay lazy (1.101 does not flag it either). For any other lint 1.101 raises, use its suggestion if it keeps the behaviour. Otherwise use `#[allow(…)]` on the item, with a comment that says why. List every lint you met and what you did.
   - **Run:** `cargo +1.101.0 clippy --workspace --all-targets --all-features -- -D warnings` on Linux, and for `x86_64-pc-windows-gnu` and `aarch64-apple-darwin` as you did for 019g-2. Also run it without features for `-p mimlys-mcp` (019g-2's seam). `cargo fmt`. The tests run in CI on 1.101.
   - **Not changed:** the release's compiler stays `RELEASE_RUSTC: 1.100.1`, the one the dry run built the archives with, and the minimum Rust version is unchanged. `then_some` is stable since Rust 1.62.
2. **Where:** a new branch from `main`'s tip (this commit), one PR, base `main`. CI must be green on it; a re-run of a macOS job that got no runner is the architect's.

**Return:** `.git-exclude/review-requests/019g-5-clippy-1-101/README.md`.
