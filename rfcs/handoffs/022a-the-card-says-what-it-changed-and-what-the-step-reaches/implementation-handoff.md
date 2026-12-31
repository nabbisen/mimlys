# Handoff 022a: the approval card says what it changed, and what the dependency step reaches

**Status.** Open (2026-12-31). [RFC 022](../../accepted/022-the-program-held-to-its-decisions.md) decisions 1 and 2.
**Base.** `main` at the commit that carries this handoff.
**First of RFC 022's handoffs.** It is small, and it is about what you consent to.

## The rule of this handoff

Read the code at the lines given first. Line numbers are those of `0.17.1`. If the code already does what an item asks, or the item is wrong, stop on that item and say so in the request; an item you find wrong is reported, not done. No part the contract covers changes: the card's `rendered.lines` keep their shape, and only the words inside a line's value change.

## Items

1. **The card says when it removed characters** (REQ-APR-003: "control, invisible and bidirectional characters removed **with a notice**"; THR-21; CLR-11).
   - Today `approval.rs:56` (the model's reason), `:309` (`quote_str`) and `:317` (`quote_value`) each call `sanitize` and discard the count (`let (clean, _)`). So a card whose arguments or reason held such characters looks exactly like one that did not.
   - Keep the count. The value the characters were removed from is followed, in the same line, by a plain note: for example `"a.txt" (2 invisible characters removed)`. Use one fixed phrase from `messages`, singular and plural.
   - Every place the card quotes external text gets it: the reason, the arguments, the paths in the "will" sentence and a tool server's name. Read `approval.rs` whole for the places.
   - Add no line and no label, so that `pending_approval.rendered` keeps its shape for a program that reads it (the Tekstide integration reads it).
   - The note counts what was removed. It never shows the characters.
   - **Tests:** a card whose reason, argument and path each hold a bidirectional control or a zero-width character shows the note on each value, in text and in `--json`. A card with none shows no note. Extend `crates/mimlys-core/src/approval/tests/card.rs` and `crates/mimlys/tests/approval_card.rs`, and name REQ-APR-003.
2. **The dependency step's card names its network** (REQ-SEC-006: the dependency step "is named as such by the declaration, the status and the approval"; THR-35).
   - Today every host tool's card reads "run the host tool … under confinement" (`approval.rs:212`), the dependency step's included. Only `status` says the step has the network (`messages.rs:713`). A person approving a `cargo fetch` or an `npm ci` could take it to run offline.
   - A host tool whose declaration has `network = true` is the dependency step (`host_tool.rs:50-53`). Its "will" sentence says so, and says that it reaches the network with no bounded destination. For example: `run the dependency step "npm-ci", which reaches the network with no bounded destination, under confinement otherwise`.
   - Read how the card finds the tool's declaration from the authorized action. The tier line stays as it is (`loop_.rs:1140`).
   - **Tests:** the dependency step's card says it, in text and in `--json`; an ordinary host tool's card does not. Name REQ-SEC-006 and THR-35.
3. **The pages.**
   - External design §10.1 (the card) gives both rules.
   - `reference/host-tools.md` shows the dependency step's card.
   - The threat register's THR-35 row names the test.

   CHANGELOG, under a new section for the next release, "Fixed": the card now says when it removed characters, and names the dependency step's network.

## Checks

`cargo test --workspace --all-features`; `scripts/check-doc-refs.sh`, `check-doc-rules.sh`, `check-req-tests.sh --strict`, `check-book-blocks.sh`. CI on the head, every platform.

## What to return

`.git-exclude/review-requests/022a-the-card-says-what-it-changed/README.md`:
- each item: done, or why not, with what you read;
- the card's text before and after, for each case;
- the CI run of the head.
