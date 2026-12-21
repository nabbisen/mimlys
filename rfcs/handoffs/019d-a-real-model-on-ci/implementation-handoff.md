# Handoff 019d — A real model on CI, three platforms (release 0.16, phase 2)

**Status (2026-12-21):** complete. #333 landed at `3aa4bff` with 019d-2, #334 (019d-3) at `b1a705a`; (reviews `.git-exclude/reviewed/handoff-019d/README.md` and `.git-exclude/reviewed/handoff-019d-2/README.md`). The model is Qwen3-4B-Instruct-2507 at Q6_K (M4 report §8).

**RFC.** [RFC 019](../../accepted/019-the-contract-kept.md), decision 6; 1.0 condition 1 (`ROADMAP.md`). **From.** The scope of 0.16 (`.git-exclude/reviewed/scope-0.16/README.md`, "019d"), authorized by the owner on 2026-12-14. 019c is complete, and this builds on its runner and guard.

**Specification** (amended before this handoff):
- **External design §22.5:** new. It is the whole behaviour: read it first.
- **External design §22.3:**
  - the mark `tested=model`;
  - the reason `model`, narrowed;
  - `init` is no longer the guard's exception.

**Purpose.**
- **CI has no model job.** No workflow names llama.cpp, Ollama or a model file (the scope's §1).
- Condition 1 of 1.0 asks for the M4 task through llama.cpp and Ollama, with native tool calls, on all three platforms, with a small pinned model.
- **The book's first hour has never run in CI:** `init`, `model probe`, `status` and the first task (`getting-started.md`). The architect walked it by hand for 0.15.
- **The guard keeps one exception, `init`,** until this job exists.

## Items

1. **The pins** (§22.5, "What they download").
   - **One file of the repository** lists every download: for each platform, the llama.cpp release archive and the Ollama release archive; and one GGUF model file. For each item it gives the address, the size and the SHA-256, and for the model its licence and the revision it comes from (a commit, not a branch).
   - **One script reads it:**
     - it downloads to a temporary name;
     - it checks the size and the SHA-256;
     - only then does it extract or move the file into place. A mismatch exits non-zero and leaves nothing to run.
     - It runs on all three runners (bash on Windows is acceptable, as for `fetch-interpreter.sh`).
   - **The model's licence:** prefer Apache-2.0 or MIT. Name it in the pins file. A licence that restricts use or redistribution needs the owner, so ask before choosing one.
   - **Ollama is given the GGUF file** through a `Modelfile`, never a pull from its registry. One hash then pins the model on both engines. If an Ollama release cannot import that file on one platform, say so rather than pull.
2. **Which small model: measured, not guessed.**
   - **Candidates:** instruction-tuned models of 0.5B to 3B parameters that have a chat template with tools (for example the Qwen2.5 Instruct family, Q4_K_M).
   - **Criterion:** the **smallest** file whose M4 runs are end to end by §22.5, three runs per cell, on every platform and both engines, within the job's time (item 4).
   - **Report** per candidate: per cell, the three outcomes (state, steps, whether `verified`), the transport resolved, and the wall time. Record the result in the M4 report as a new section ("§8, the small model on CI"). The repair is reported, never required.
   - **Where:** measure **on CI runners, from your branch**, never on this machine. Running downloaded engines here is not covered by the owner's decision, and the machine's thermal limit makes CPU inference here a poor measure. A workflow file used only for the measurement is removed before the PR is ready, or kept by `workflow_dispatch` only if you argue for it.
3. **The end-to-end test.**
   - Add a test beside `m4_real_engine_repairs_the_defect` (`tests/m4_demo.rs`), or a target of its own. Give it §22.5's verdict:
     - a terminal state or the user's wait;
     - no runtime error;
     - `decision_transport` resolved to `tool_calls`, read from what the run records, not assumed.
   - **It needs an engine.** In the model job, its absence **fails**. Every other job skips the test **by name** (libtest's `--skip`), as the page runner is skipped.
   - **Widen the rule test** `req_eng_009_the_page_runner_runs_in_its_own_job_only` (or a sibling it calls) so that it holds both:
     - every `cargo test` line outside the model job skips the model tests;
     - the model job runs them and skips nothing of its own.
   - `m4_real_engine_repairs_the_defect` keeps its environment variables and its verdict (the run B tool). Its `eprintln!("skipped…")` return is today's, so leave it, but name it in the request.
4. **The model job** (`ci.yml`, a job of its own; one row per platform and engine, or per platform with both engines in turn: your choice, with the reason).
   - `permissions: contents: read`, no `secrets.*`, and nothing that sends a token with a download.
   - The cache key is the pins file's hash, and the cached files are checked again before use.
   - **The engine:** started in the background at its usual address (`llama-server` on `127.0.0.1:8080` with `--jinja`; Ollama on `127.0.0.1:11434`). The job waits for it to answer, with a bound, and fails with the engine's log if it does not. The engine is stopped at the end, whatever happened.
   - **What runs:** the end-to-end test, then the book's `tested=model` blocks (item 5).
   - **A time limit per job.** Give the times you measured. If one platform's job cannot finish in a sane time, that is RFC 019's cut point. Say so and propose it; do not weaken the verdict.
5. **The book's model blocks.**
   - **The runner:** a `tested=model` block runs only in the model job, by the page runner's rules, with the engine at its usual address. The check (`check-book-blocks.sh` and its parser) accepts the mark; add fixtures for it, and for a malformed one.
   - **The guard:** `tested=model` counts as tested. The exception for `init` is removed, and the guard then has none.
   - **`getting-started.md`:**
     - `init`, `model probe`, `status` and the first task become `tested=model`, on both families.
     - `init` must run without a terminal: write the block a person can also type (with `--yes` and the flags it needs), and say in one sentence what `--yes` answers and that without it `init` asks.
     - The first task runs "in your own project's folder": the world gives the page a project with a failing test, as the page says. Nothing on the page names the world.
     - The `llama-server -m …7b…` lines stay `untested=model` (they start an engine with the 7B file).
   - **Every other `untested=model` block** (`configuration.md`, `external-tools.md`, `host-tools.md`, and any other) either runs as written in the job and becomes `tested=model`, or keeps `untested=model` with §22.3's narrowed reason true of it. List each block with its decision in the request.
6. **CHANGELOG:** one Added line (the model jobs, the mark `tested=model`). Read the diff from line 1.

## Tests

- The check's fixtures for `tested=model` (accepted, and a malformed mark refused).
- The guard without exceptions: a mutation that drops `init`'s `tested=model` block fails it.
- The rule test, widened as item 3 says.
- The pins script: a test (in `scripts/` or a Rust test over a fixture file) shows that a file whose hash does not match is refused and nothing is left in place.
- The end-to-end test, run in the model job on every platform and engine.

## Mutations

1. A byte of a pinned hash changed: the job fails before extracting or running anything.
2. The model job's line without the end-to-end test: the rule test fails.
3. The skip of the model tests taken out of one other job: the rule test fails.
4. `init`'s block marked `untested=model` again: the guard fails.
5. The transport check of the end-to-end test removed, and the model forced to the JSON transport (`decision_transport = "json"` in the test's configuration): the test fails.

## Return

`.git-exclude/review-requests/019d-a-real-model-on-ci/README.md`. Include:
- the measurement table (item 2) and the model chosen, with its licence;
- the pins file;
- each job's times;
- each model block with its decision (item 5);
- the five mutations and their output;
- CI on the head, every job, with the skip lines against the baselines (not served 28, 28, 21, 25; skipped tests 0, 0, 0, 2, Rosetta 0, minimum Rust version 0; other skips 0, 0, 0, 2). Name any new skip line the model job adds, and its baseline.

## After review: 019d-2 (the cache within its limit, a download that resumes; before #333 lands)

**Status (2026-12-21):** landed at `3aa4bff`. **From.** The review of 019d (`.git-exclude/reviewed/handoff-019d/README.md`). #333 is sound, and the model chosen stands. It lands, as one fast-forward, once these are done and every job of its head is green. External design §22.5 is amended first: its bullet "The downloads are cached by hash". For the agent; push to the same branch.

1. **The cache fits.**
   - **The fault.** The model job's cache key is the platform, the engine and the pins file's hash, and each entry holds the 3.3 GB model; the Ollama entries also hold that engine's archive. The six entries come to about 23 GB, against the repository's 10 GB. On 2026-12-21 the repository held 11 GB in **seven** entries: two model entries (4.8 GB and 3.3 GB) and five others. Every other Rust cache had been evicted (`gh api repos/nabbisen/mimlys/actions/cache/usage`, `gh cache list`).
   - So each run downloads the model again, and the other jobs build from cold. That is the likely cause of the Windows download that timed out, and of Windows `check` at 51 minutes, against 42 to 46 before.
   - **The model:** one cache entry, keyed by the model's SHA-256 alone, shared by the three platforms and both engines (`enableCrossOsArchive`, at a path relative to the workspace, the same on every platform). Checked again after restore, as now.
   - **The engines:** cache llama.cpp's archives (tens of MB). **Do not cache Ollama's**: download them from their release on each run, checked as every download is.
   - **The Rust cache of the model job:** share the key the `check` job of the same platform uses, if its build fits; otherwise keep it, and say the size.
   - **Measure it.** After a run of every job, give `gh api repos/nabbisen/mimlys/actions/cache/usage` and `gh cache list` (key, size), and show that the model jobs' entries leave room for the others, the Rust caches of every job.
   - **The cache entries you made** on the branch (`model-pins-*`) are removed once the new keys are in use (`gh cache delete <key>`), so that they stop evicting the others. Name each one you remove.
2. **A download that resumes** (your question 1, accepted).
   - `curl -C -` on the `.part` file, so that a retry continues;
   - `--speed-limit 100000 --speed-time 60`;
   - a `--max-time` per attempt;
   - a bounded number of retries.
   - The size and the SHA-256 are checked on the whole file, as now.
   - `timeout-minutes: 90` is accepted, if the times call for it.
   - **Test:** `test-model-pins.sh` shows that a `.part` left by an interrupted transfer is continued, and that a wrong whole file is still refused.
3. **CHANGELOG:** none beyond 019d's line.

**Answers to the questions of the request.**
- **(1)** As item 2. The dev team pushes the change; that is one more CI round, and it is needed anyway for item 1.
- **(2)** The third party's conversion stays, with its source and the reason in the pins file, as written.
- **(3)** Qwen2.5-3B-Instruct not measured: right.
- **(4) Ollama forced to the CPU** (`PARAMETER num_gpu 0`): accepted. §22.5 already says "on the CI runner's CPU", and it is the counterpart of llama-server's `-ngl 0`.
- **(5)** `host-tools.md:180` as `untested=illustration`: accepted. It shows a run in the reader's own Rust project, with a host tool they declare.
- **(6)** The model blocks run in the llama-server rows only, as the pages name `--engine llama-server`: right.
- **(7)** The Windows configuration file, refused if present and removed only when the page made it: accepted.
- **(8)** `init --yes` downloads the pinned interpreter: product behaviour, checked by its hash. Fine.
- **(9)** The pins test not run on Windows: accepted. The script itself runs there in every model job, on the real files.
- **(10) The history:** no squash. `main` keeps each signed-off commit as it is; the measurement is part of the record.

**Return.** `.git-exclude/review-requests/019d-2-the-cache-within-its-limit/README.md`. Include:
- the diff;
- the cache use before and after, with keys and sizes;
- the entries removed;
- the test of a resumed download;
- CI on the head, every job green, with the skip lines against the baselines.

## After landing: 019d-3 (main's caches within the limit)

**Status (2026-12-21):** landed at `b1a705a`; `main`'s cache 7.69 GB in 17 entries after the five stale entries were deleted (review `.git-exclude/reviewed/handoff-019d-3/README.md`). **From.** The review of 019d-2 (`.git-exclude/reviewed/handoff-019d-2/README.md`). §22.5 asks that the model jobs leave room for the other jobs' caches. On `main` they do not yet. For the agent; open a new pull request from `main`.

**The fault, read on 2026-12-21 after `main`'s first run with the model jobs** (run 50726918969, green):
- `main` alone holds **11.03 GB in 22 entries**, all of scope `refs/heads/main`, against the limit of 10 GB. So GitHub evicts the least recently used entries on every run, and the jobs build cold in turn.
- The model entry is 3.14 GB. The rest is Rust caches:
  - `check` on four platforms, 2.7 GB;
  - `rosetta`, 0.68 GB;
  - `msrv`, 0.60 GB;
  - `package`, **0.88 GB**;
  - `book-blocks`, 0.57 GB;
  - `book-blocks-run` on three platforms, **1.73 GB**;
  - `rules`, 0.09 GB.
- The estimate of 7.6 GB in the 019d-2 request (and my 9 GB) missed `package` and the book jobs, which had been evicted when it was measured.

**The change.**
1. **`package`, `book-blocks` and `book-blocks-run`: read the `check` job's Rust cache of the same platform, and write none.**
   - Use `shared-key: check` and `save-if: false`, as the model job already does.
   - This removes five entries, about 3.2 GB, and leaves about 7.9 GB.
   - **Keep `rosetta` and `msrv` as they are:** their toolchain or target differs from `check`'s, so `check`'s cache would not serve them.
2. **Measure it.**
   - After one push of the change to the PR, and after it lands, give `gh api repos/nabbisen/mimlys/actions/cache/usage` and `gh cache list` (key, size, ref).
   - Give each changed job's time before (run 50726918969) and after. A job that gets much slower is named, with what it costs.
   - `book-blocks-run` on macOS has no `check` job of its own platform (`macos-latest` runs `check`; confirm the keys match).
3. **Old entries.** Once the new keys are in use, delete `main`'s stale entries of these jobs (`gh cache delete`, naming each one). Delete nothing else.
4. **CHANGELOG:** none (CI only).

**Return.** `.git-exclude/review-requests/019d-3-mains-caches-within-the-limit/README.md`. Include:
- the diff;
- the cache use before and after;
- the jobs' times;
- CI on the head, with the skip lines against the baselines.
