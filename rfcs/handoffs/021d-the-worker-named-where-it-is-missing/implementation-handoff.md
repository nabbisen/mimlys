# Handoff 021d: the worker named where it is missing

**Status:** done (#355, `7669d6d`, 2026-12-31). 0.17.1 is released with it. Opened 2026-12-30. [RFC 021](../../done/021-the-documentation.md) Amendment 2: two pages say the worker runs "a task's actions"; and a missing worker's reason does not say what is missing or what to do. **No change to what the program decides:** the tier's rule, the tools offered, the card, and every word and field of the contract stay as they are.
**Input.** A partner's letter (`.git-exclude/upstream/tekstide/receive/tekstide-to-mimlys-a-run-without-its-worker-2026-12-30.md`). With `mimlys` copied without `mimlys-worker`, `status` says `core`, with every clause `unavailable: cannot spawn the worker: …`. The partner then read a `write_file` that ran as having lost its confinement. It had not, as the architect's reading below shows.
**Base.** `main` at the commit that carries this handoff. 021b and 020e are in progress; this touches none of their files (021b item 8 owns `readiness.rs` and `messages/first_hour.rs`: leave them).

## What the code does (the architect's reading; confirm it first)

- The built-in file tools run **in `mimlys` itself**, through one `cap_std` handle rooted at the task's copy of the project (`mimlys-exec/src/builtin.rs:1-4`; `workspace.rs` about 686). The worker never runs them, in either tier.
- The worker runs only `run_script`, `run_wasm` and host tools (`mimlys-exec/src/tools.rs:140`; `worker.rs:1-5`).
- Without a worker, the probe gives every clause `unavailable` with the spawn's error (`worker.rs:319-327`, `confine.rs:188`). So the tier is `core`, and host tools are not offered (`app.rs` about 966). `run_script` and `run_wasm` are still offered, and an execution of either ends as `host_fault` with `detail: unavailable` and no reason (`worker.rs:695-700`; the spawn's error goes only to the log). That is by design: external design §18's `unavailable` row says "a worker … that cannot be reached is not this error".
- **So nothing loses its confinement.** What is lost is `run_script`, `run_wasm` and host tools, and the pages do not say so.

If the reading differs anywhere, stop on that point and say so in the request.

## Items

1. **The pages say what the worker runs:**
   - `docs/src/glossary.md` ("worker", and the "sandbox" entry if it needs it) and `docs/src/install.md`'s first paragraph: the worker runs `run_script`, `run_wasm` and host tools; the built-in file tools run in `mimlys`, through a handle that reaches only the task's copy;
   - without the worker those three cannot run, and `status` says why.
   - One sentence each; the rules of RFC 021 apply.
2. **A missing worker is named.**
   - At startup, before the probe: when the worker binary (`app.rs`, `worker_binary()`) is not a file, the probe's reason says so, with the path and what to do. For example: "`mimlys-worker` is not at `<path>`: put it beside `mimlys` (Install)". The spawn's operating-system error is not repeated five times.
   - The log line of a failed spawn (`worker.rs:698`) says the same. The observation's `host_fault` keeps its shape: `detail: unavailable`, no new field.
   - A worker that is there but cannot start keeps today's reason.
   - **Text only**, in the contract's sense: no new field, error kind, `ready:` reason or component word. Messages stay within LIM-I5 characters.
3. **Tests:**
   - with `MIMLYS_WORKER_BIN` naming a path that does not exist (debug builds), `status --json` gives `core`, and each mandatory clause's reason names the path. One execution of `run_wasm` gives `host_fault` with `unavailable`, and a `write_file` still runs;
   - a mutation (the check removed) that makes the test fail;
   - run on Linux, and on CI for macOS and Windows (the `.exe` name).

## What is not done, and why (RFC 021 Amendment 2)

- **No line on the approval card for a tier.** The card describes the action, and the action is the same in either tier: the built-in tools never run in the worker, and a host tool is never offered in `core`. A line on every card would suggest a risk that is not there.
- **No refusal to run.** `core` is a supported tier, and a task of file tools is as safe without the worker. An unreachable worker is an execution's outcome by design (external design §18).

## Checks

- `cargo test` of the crates touched, by the thermal rule.
- `sh scripts/check-doc-refs.sh`, `check-book-blocks.sh`; `mdbook build docs` and the link check.

## What to return

`.git-exclude/review-requests/021d-the-worker-named-where-it-is-missing/README.md`: the reading confirmed (or where it differs, with lines); the diff of the two pages; the reason's text as printed; the tests and the mutation; CI on the head.
