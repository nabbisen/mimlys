# Handoff 014e — Release candidate 0.14.0

**Scope.** `ROADMAP.md`, "Release 0.14". Its three phases are landed on `main`:
- **phase 1:** 014a with 014a-5 (a long-lived process), and 014b to 014b-7 (the control API, request ids);
- **phase 2:** 014c to 014c-6 (the daemon on Linux and macOS);
- **phase 3:** 014d with 014d-5 (Windows, on-demand start, the book's page, `toolchain` through the daemon).

**The owner authorized preparing the release, its tag and its publish on 2026-11-29.** The tag, the publish and the GitHub release are the architect's, after the candidate's review.

**Model.** Handoff 015d (0.13.0). Nothing is private, so the candidate branch is pushed for CI as usual.

**The machine's limit:** the handoffs' common rule, nice 40 and the thermal guard. Read the temperature in its own command.

## 1. Before the candidate: one test

**`revoke --all` is never sent twice** (the lead's mutation of 014d-5, which survived every test).
- **The test:** a connection cut after `revoke --all` was sent (the seam `MIMLYS_DAEMON_CUT_ANSWER`). The client does not send it again, and says to run it again. Beside it, a cut `revoke <path>` is sent again once, under the same id.
- **Mutation:** `revoke --all` sent again. Say which test kills it.

## 2. Versions and the CHANGELOG

- **Versions:** make every crate `0.14.0`, with every inter-crate pin and `Cargo.lock` agreeing.
- **The section:** `## [0.14.0] - <date of the green run>` holds "Unreleased".
- **`### Security` leads.**
  - **What 0.14 adds:** a new local surface, the daemon's socket and pipe (THR-39). Say what guards it, in a user's words: only your account reaches it, both ends check each other, the daemon refuses its own tree, and a changed configuration or secret is refused. State the residual.
  - **What 0.14 fixes:** say whether any fix of 0.14 closes a vulnerability of 0.13.0, from the review files of 0.14 (`handoff-014a` to `handoff-014d-5`; not `audit-*` or `scope-*`). If none does, say so in one sentence, and do not invent one.
- **"Changed" leads with what an upgrading user meets first:**
  - the daemon is opt-in, and nothing changes until you start one (`mimlys daemon start`, or `serve = "on_demand"`);
  - the worker now leads a session of its own in both modes;
  - events carry `request_id`, `workspace.promotion_failed` carries `error_kind` and `error_detail`, and a first stop signal during a step writes one `task.pause_requested`;
  - `status` lists tasks that have not started;
  - LIM-O2's register row says `fixed` (it was never configurable).
- **The versions sentence:**
  - `CONFIG_VERSION` 2, with the new keys `daemon_idle` and `serve` additive;
  - `SCHEMA_VERSION` 4, `EVENT_SCHEMA_VERSION` 2, `ACTION_SCHEMA_VERSION` 2, `RECORD_VERSION` 1 and the worker's `PROTOCOL_VERSION` 2, unchanged;
  - the daemon's frame version 1, new.

  Check each against the code at the candidate's head.
- **Going back to 0.13.0, checked with the real 0.13.0 binary,** as 015d did. Write down what happens:
  - on a store that 0.14 wrote: events with `request_id`, `error_kind`, `error_detail`, and `daemon.refused`, a word 0.13.0 does not know;
  - on a registry with a daemon's record;
  - with a 0.14 daemon running on the store;
  - with a configuration that has `daemon_idle` or `serve`. 0.13.0 refuses an unknown key, so the notes must say to remove them before going back.

## 3. Documents

- **`README.md`:** the release line, and "Upgrading from 0.13.0".
- **ROADMAP's status line:** 0.14.0 released. Its milestone table says M9 is in 0.14.
- **RFC 014 moves from `accepted/` to `done/`,** since it is delivered whole. Its Status line says so. DR-002's row in requirements §25 stays as amended.
- **The book's getting-started version sentence,** and every page a review file of 0.14 names.
- **The threat register's review row for 0.14 is the architect's;** leave it.

## 4. The gate

On the branch, under the machine's limit:
- fmt; clippy on Linux, and for macOS and Windows with the C compiler stubbed;
- `cargo test --workspace --all-features --no-fail-fast`, the signal tests alone;
- the served run (`MIMLYS_TEST_SERVED=1`);
- `cargo deny check`; the scripts; `mdbook build docs`;
- `cargo publish --workspace --dry-run` at 0.14.0 **on a clean registry cache**.

Then CI on the draft PR, every job:
- **the embedded skips:** 0 everywhere but windows-latest's 2;
- **`not served on …`:** against 014d-5's baseline (23, 23, 17, 20), each name with its reason;
- **the delegated step's clause lines** on the Ubuntu job;
- **the `interpreters` workflow.**

## 5. The release notes

`release-notes-0.14.0.md`, beside the request, built from the CHANGELOG:
- **Read this first:**
  - the daemon is opt-in, and how to start it;
  - going back to 0.13.0 (§2): the keys to remove, and that the daemon must be stopped first.
- **Install.**
- **What is new:**
  - a task followed, approved, answered or cancelled from any terminal;
  - `mimlys daemon start|stop|restart|status`, and `serve = "on_demand"`;
  - `--detach`;
  - one queue for your tasks.
- **Who can reach a daemon,** in a user's words, with THR-39's residual.
- **Changed, if you script mimlys:** the new JSON fields and events, and `status`'s mode line.
- **Platforms:** the daemon on all three; what Windows does differently (a named pipe; a killed daemon leaves no pipe).
- **Known limitations:**
  - the tests that cannot go through a daemon, and why, said once;
  - a process that leaves the daemon's tree is not caught;
  - the residuals of the threat register that still stand.

No security advisory, as for 0.10.0 to 0.13.0, unless you think the owner's reason no longer holds.

## 6. Return

`.git-exclude/review-requests/014e-release-0.14.0/README.md`, with the notes beside it. It holds:
- the branch's head and its commits;
- the CI runs, and the skip and `not served` lines;
- the gate's results;
- the dry run's tail;
- the 0.13.0 checks;
- anything you could not do.

The commands that push to `main`, tag, publish and create the release are not yours. Close your throwaway PRs and delete their branches when their result is in the request.
