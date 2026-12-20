# Handoff 019h — A decision names what it answers (release 0.16)

**Status (2026-12-20):** landed at `eb5ffc6` (#331; review `.git-exclude/reviewed/handoff-019h/README.md`); 019h-2 landed at `520b7d4` (#332; review `.git-exclude/reviewed/handoff-019h-2/README.md`). 019h is complete.

**RFC.** [RFC 019](../../accepted/019-the-contract-kept.md), Amendment 1, decision 10. **From.** A partner's letter of 2026-12-19, confirmed against the code at `986ac42`. The owner sent our reply, which commits this to 0.16. It does not depend on 019c-9, and the two can go side by side: they touch different files, except `CHANGELOG.md`.

**Specification** (amended before this handoff):
- **REQ-APR-007:** the sentence "A decision names what it answers…".
- **External design §5:** the rows of `approve_action` and `reject_action`.
- **External design §10.4:** new. Read it first; it is the whole behaviour.
- **RFC 019:** Amendment 1, and the Compatibility list's additive entries.

**Purpose.**
- `Request::ApproveAction` and `RejectAction` carry the task only (`crates/mimlys-core/src/api.rs:205-219`).
- `approve_action` and `reject_action` decide whatever is pending when they arrive (`runtime/control.rs:1500`, `:1560`, through `pending_approval_of` at `:2151`).
- The follower shows a card (`interaction.approve`, `crates/mimlys/src/follow.rs:1156`), then sends `client.approve_action(task_id, None)` (`:1162`). The plan's card does the same (`:1185-1199`).
- **The case.** Under the daemon, a grant from a second terminal, or a revoke of a grant the action did not use, withdraws the waiting request and asks it again under a new `approval_id` (§16.2, handoff 019a-3). The first terminal's `a`, `r` or `h` then answers a request its person never saw, under a grant set they never saw. A plan rejected elsewhere, then replaced by the model's next version, does the same to the plan gate.
- **Why now:** an approval is the point where a person stands between the model and an action, and 1.0 freezes what these requests and commands are.

## Items

1. **The requests name what they answer** (`mimlys-core`).
   - `ApproveAction` and `RejectAction` gain `approval_id: Option<ApprovalId>` and `plan_version: Option<u32>`, both skipped when absent.
   - **Both given, or the one that does not fit what the task waits for** (an `approval_id` to a plan, a `plan_version` to an approval): `invalid_request`, naming the field.
   - **One given, and no longer pending:** `state`, deciding nothing. The detail is the task's (`state`, and `pending` while it waits, as today's `state` errors), plus `approval_id` or `plan_version` of what waits now, when something does.
   - **The comparison is made where the decision is made.** Compare in the same critical section that reads the pending request and writes the decision: under whatever holds a grant's "asked again" out today, so that no write can come between the comparison and the decision. Name in the request what holds it.
   - Neither given: today's behaviour, unchanged.
2. **The CLI's prompt names what it showed** (`follow.rs`).
   - The approval card sends the `approval_id` of the request it showed; the plan's card sends the plan's version.
   - **On the `state` refusal** the follower reads the task again and:
     - if a new card waits, says one line first (`the request was asked again: here it is as it stands now`, or `the plan was replaced: here is the new one`), then shows it;
     - if nothing waits (the other place decided), follows the task as it would after its own decision, and says nothing of a decision it did not make.
   - A grant chosen at the card (`[g]`) is not a decision: it names nothing, as today.
   - Every other error is reported as today.
3. **The flags** (`approve`, `reject`).
   - `--approval <id>` and `--plan <version>`, at most one, refused together by the parser.
   - The `<id>` may be a prefix of four characters or more. Resolve it against the task's approval requests, all of them and not only the pending one, as `revoke` resolves a grant (`commands/revoke.rs`, `resolve_grant`): none matches, `not_found`; more than one, `invalid_request` asking for more characters. Send the full id, so that the runtime compares the full id.
   - Without a flag, `approve <task>` and `reject <task>` keep their meaning.
4. **The book and the CHANGELOG.**
   - `docs/src/reference/cli.md`: the two rows, and the `state` refusal's detail keys in the `--json` table.
   - `how-a-task-runs.md`, the "Approvals" paragraph: one or two sentences saying that a card answers only itself, and what the prompt says when the request was asked again. No new tested block is required; if you add one, it must run on both families (019c's guard).
   - `CHANGELOG.md`: one Fixed line (the prompt answered whatever was pending) and one Added line (the fields, the flags and the detail keys). Read `git diff origin/main -- CHANGELOG.md` from line 1: the title and preamble intact.

## Tests

Each named `req_apr_007_…`, with a doc comment that states its mutation.
- **The runtime, unit:** a stale `approval_id` is refused with `state`, its detail names the new request, and nothing is written: no event, and the new request is still pending. The same for a stale `plan_version`. Both fields given, and the wrong field for the wait, each give `invalid_request`. A current id decides as today.
- **The prompt, embedded and served:** a card is shown; another client grants (so the request is asked again) before the key. The key is refused, the line is said, and the new card is shown; answering it decides the new request. Use the seam the prompt tests already use for the key; do not sleep for the race.
- **The prompt, decided elsewhere:** another client approves while the card is shown. The prompt's key is refused, no line claims a decision it did not make, and the follower follows the task.
- **The flags:** `approve --approval <stale>` exits 1 with `state` and the detail keys under `--json`; a prefix of three characters is refused by the parser or as `invalid_request`; an ambiguous prefix asks for more characters; `--approval` with `--plan` is a usage error (exit 2).
- **The plan gate:** a plan-first task, the plan's card, and a rejection from another client: the key is refused and the new version is shown.

## Mutations

Run each alone, and report it with its diff and its output:
1. The runtime's comparison removed.
2. The follower sends `None`.
3. The flag is parsed but not sent.
4. The follower's refusal path shows the old card again instead of reading the task.

## Return

`.git-exclude/review-requests/019h-a-decision-names-what-it-answers/README.md`. Include:
- the diff's map;
- what holds the comparison and the decision together (item 1);
- the four mutations and their output;
- CI on the head, with the skip lines of the four `check` jobs, Rosetta and the minimum Rust version against the baselines (not served 28, 28, 21, 25; skipped tests 0, 0, 0, 2, Rosetta 0, minimum Rust version 0; other skips 0, 0, 0, 2).

## After review: 019h-2 (a key that decided nothing says so; a name of the other kind is `state`)

**Status (2026-12-20):** landed at `520b7d4`. **From.** The review of 019h (`.git-exclude/reviewed/handoff-019h/README.md`). External design §10.4 is amended first: its first two bullets. For the agent; one PR, on `main`.

1. **A name of the other kind is `state`, not `invalid_request`** (`control.rs`, `answering_fits`).
   - **The case.** A person reads plan card v1. Another terminal approves the plan, and the task runs and proposes an action that waits for approval. The person's key then sends `plan_version` 1 while the task waits for an approval. Today that is `invalid_request`, which `refusal()` does not read again, so the command ends with an error where it should go on. The fault is the spec's (§10.4 said "the one that fits what the task waits for"); it is amended.
   - Only **both** fields at once stays `invalid_request`. A name of the kind the task does not wait for now is `NotPending` (`state`), with the detail of what waits now, like any other name that is not pending.
   - Test: the case above, embedded through the runtime (unit) and through the prompt with a daemon. Mutation: the cross-kind arm kept as `invalid_request`.
2. **A key that decided nothing says so** (`follow.rs`; answers the agent's question 2).
   - Today, when the refused request is not asked again, nothing is said: the person pressed `a`, then sees a different card, or the task go on, and may think the key counted. If the other place rejected, they believe they approved.
   - After a `NotPending` refusal, when no card waits for the same action (or no new plan version waits), say one line before anything else: `your key decided nothing: that request is no longer pending` (or `…: that plan is no longer pending`; the words are yours, and they must say both facts). Then go on as today.
   - Do not say who decided or how: the follower does not know it (a revoke can withdraw, a cancel can end), and the store records it.
   - `the request was asked again` stays for the same action, as built.
   - Test: the "decided elsewhere" test now asserts the new line once, and still that no line claims a decision. A new test covers a request decided elsewhere followed by a card of another action: the new line, then that card, and not `asked again`. Mutation: the new line removed.
3. **`revoke`'s short prefix matches `--approval`'s** (`commands/revoke.rs`, `resolve_grant`; answers the agent's question 5).
   - A prefix of fewer than four characters says `no active grant starts with ab` (`not_found`), which can be untrue.
   - Make it `invalid_request` with the remedy, in `--approval`'s words. Share the one helper if it fits.
   - Test and mutation, as for the flag's.
4. **The book and the CHANGELOG.**
   - `how-a-task-runs.md` ("A card answers only itself") and `cli.md`: the new line, and the `state` refusal for a name of the other kind.
   - **Edit the two 019h lines** in `CHANGELOG.md` `[Unreleased]` rather than adding new ones: they describe 0.16's behaviour, which no release has shipped yet. Remove "says nothing of a decision it did not make", and "and the one that fits what the task waits for, or `invalid_request` naming the field". Add one Fixed line for `revoke`'s prefix.
   - Read the CHANGELOG's diff from line 1.

**Answers to the other questions of 019h's request.**
- **(1) The prompt's tests, served only:** enough. No seam.
- **(3) The refusal kept across a `running` re-read:** right. With item 2 the rule is: the first card or end that follows the refusal gets one of the two lines.
- **(4) `pending` as the record's object:** keep it; one shape with `task show --json`.
- **(6) The message names the id:** fine.

**Return.** `.git-exclude/review-requests/019h-2-a-key-that-decided-nothing/README.md`: the diff's map, the mutations with their output, and CI on the head with the skip lines against the baselines.
