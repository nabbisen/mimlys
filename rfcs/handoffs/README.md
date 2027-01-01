# Implementation handoffs

Handoffs are companion execution documents for RFCs (RFC 000, "Companion handoffs"). Their state is the state of their RFC. Each directory holds:

- `implementation-handoff.md` — scope, module layout, types, behaviours with requirement ids, tests, and what to return;
- `task-breakdown-pr-plan.md` — ordered pull requests with dependencies;
- `acceptance-qa-checklist.md` — what the reviewer checks, keyed to requirement ids.

## Milestone M1 — read and implement in this order

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [001 Task state machine and action lifecycle](./001-task-state-machine-and-action-lifecycle/implementation-handoff.md) | [RFC 001](../done/001-task-state-machine-and-action-lifecycle.md) | — |
| 2 | [002 Decision schema, validation and built-in tools](./002-decision-schema-and-validation-order/implementation-handoff.md) | [RFC 002](../done/002-decision-schema-and-validation-order.md) | 001 |
| 3 | [003 Effects, grants and approvals](./003-effects-grants-and-approvals/implementation-handoff.md) | [RFC 003](../done/003-effects-grants-and-approvals.md) | 001, 002 |
| 4 | [004 Persistence and recovery](./004-persistence-checkpoints-and-recovery/implementation-handoff.md) | [RFC 004](../done/004-persistence-checkpoints-and-recovery.md) | 001–003 |
| 5 | [010 CLI, configuration and the M1 demonstration](./010-cli-and-operator-interface/implementation-handoff.md) | [RFC 010](../done/010-cli-and-operator-interface.md) (M1 part) | 001–004 |

## Milestone M2

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [005 Execution worker, sandbox profile, confinement probe](./005-execution-worker-and-sandbox-profile/implementation-handoff.md) | [RFC 005](../done/005-execution-worker-and-sandbox-profile.md) | 001–004, 010 |
| 2 | [005b The interpreter download survives a flaky network (0.8)](./005b-download-robustness/implementation-handoff.md) | RFC 005; 011g's CI | 005 |

## Milestone M3

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [006 Snapshots, rollback, promotion, lifecycle, fork](./006-workspace-snapshots-and-promotion/implementation-handoff.md) | [RFC 006](../done/006-workspace-snapshots-and-promotion.md) | 001–005, 010 |

## Milestone M4

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [007 Context assembly, compression, redaction, measurement](./007-context-assembly-and-observation-pipeline/implementation-handoff.md) | [RFC 007](../done/007-context-assembly-and-observation-pipeline.md) | 001–006, 010 |
| 2 | [008 The OpenAI-compatible backend adapter](./008-model-backend-adapter/implementation-handoff.md) | [RFC 008](../done/008-model-backend-adapter.md) | 007 |
| 3 | [007b The fixed instructions: the goal is the task (0.8)](./007b-instructions-the-goal-is-the-task/implementation-handoff.md) | RFC 007; finding of L1 | 007, 008 |
| 4 | [008b Spike S2: how the decision reaches a small local model](./008b-decision-format-spike/implementation-handoff.md) | RFC 008; M4 report §6 | 007b |

## Release 0.9

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [009b Four advisories against locked dependencies](./009b-dependency-advisories/implementation-handoff.md) | RFC 009, RFC 004 | — |
| 2 | [012 Decisions as native tool calls](./012-decisions-as-native-tool-calls/implementation-handoff.md) | [RFC 012](../done/012-decisions-as-native-tool-calls.md) | 007b, 008b, 009b |
| 3 | [011i The sweeper's stream test needs a margin](./011i-sweeper-test-margin/implementation-handoff.md) | RFC 011 | 011c |
| 4 | [012b Release candidate 0.9.0](./012b-release-0.9.0/implementation-handoff.md) | RFC 012 (complete with 0.9.0) | every 0.9 handoff |

## Release 0.10

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [013 Operation on one machine, part one (M7a)](./013-operation-on-one-machine/implementation-handoff.md) | [RFC 013](../done/013-operation-on-one-machine.md) decisions 1 to 4 | — |
| 2 | [008c One HTTP stack, one sha2](./008c-dependency-hygiene/implementation-handoff.md) | RFC 008 | — |
| 3 | [011j Linux: narrow /etc and /opt](./011j-linux-read-set/implementation-handoff.md) | RFC 011 | — |
| 4 | [004b Event and action schema versions](./004b-schema-versions/implementation-handoff.md) | RFC 004 | — |
| 5 | [012c The engine context warning (B5)](./012c-engine-context-warning/implementation-handoff.md) | RFC 012 | — |
| 6 | [002b Test hygiene](./002b-test-hygiene/implementation-handoff.md) | RFC 002 | — |
| 7 | [010b A book page on the request-to-response flow](./010b-request-to-response-page/implementation-handoff.md) | RFC 010 | 013 (its storage words) |
| 8 | [009c rypsok 0.9.0, compatibility measured](./009c-rypsok-0.9.0/implementation-handoff.md) | RFC 009 | — |
| 9 | [009d What rypsok's reply changes in mimlys](./009d-rypsok-letter-changes/implementation-handoff.md) | RFC 009 | — |
| 10 | [011k Spike S3: one Verus proof of the permission-lock decision](./011k-verus-spike/implementation-handoff.md) | RFC 011 | — |
| 11 | [016 The first Verus proof lands](./016-formal-proofs-with-verus/implementation-handoff.md) | [RFC 016](../done/016-formal-proofs-with-verus.md) | 011k |
| 12 | [011l Linux read set, follow-up](./011l-linux-read-set-follow-up/implementation-handoff.md) | RFC 011 | 011j |
| 13 | [009e rypsok 0.10.0, compatibility measured](./009e-rypsok-0.10.0/implementation-handoff.md) | RFC 009 | 009c, 009d |
| 14 | [009f Can a stale tool list reach mimlys?](./009f-rmcp-tool-list-cache/implementation-handoff.md) | RFC 009 | 009e |
| 15 | [017 The worker and the interpreter modules admitted by their files](./017-admit-files-not-their-directories/implementation-handoff.md) | [RFC 017](../done/017-admit-files-not-their-directories.md) | — |
| 16 | [002c A rejection reaches the model with its reason and detail](./002c-rejections-reach-the-model/implementation-handoff.md) | RFC 002, RFC 007 | 002b, 010b |
| 17 | [004c The next start finishes or undoes a pending snapshot journal](./004c-snapshot-journals-at-start/implementation-handoff.md) | RFC 004, RFC 006 | — |
| 18 | [010c The log carries the step's ids; `debug_prompts` does what it says](./010c-logs/implementation-handoff.md) | RFC 010 | — |
| 19 | [002d Test hygiene, follow-up](./002d-test-hygiene-follow-up/implementation-handoff.md) | RFC 002 | 002b |
| 20 | [010d One stop signal must end `mimlys run`](./010d-one-stop-signal/implementation-handoff.md) | RFC 010 | — |
| 21 | [010e A stop signal interrupts only what can be undone](./010e-interrupt-what-can-be-undone/implementation-handoff.md) | RFC 010 | 010d |
| 22 | [011m No Unix socket outside the write set; a tool's tree ends with it; a tool writes only its own task's workspace](./011m-unix-sockets-tool-tree-task-write-set/implementation-handoff.md) | RFC 011 | — |
| 23 | [006b Promotion is always reversible; snapshots survive unusual names](./006b-promotion-always-reversible/implementation-handoff.md) | RFC 006 | — |
| 24 | [003b The approval card hides no argument; a stop signal at a prompt ends the process](./003b-approval-card-and-prompts/implementation-handoff.md) | RFC 003, RFC 010 | — |
| 25 | [009g Every MCP request is bounded; a destination is a string; what a server sends is cleaned](./009g-mcp-requests-bounded/implementation-handoff.md) | RFC 009 | — |
| 26 | [002e A failed restore is never silent; recovery survives a crash; a built-in never blocks](./002e-loop-and-built-ins-audit/implementation-handoff.md) | RFC 002, RFC 004 | — |
| 27 | [013b Release candidate 0.10.0](./013b-release-0.10.0/implementation-handoff.md) | RFC 013 (part one complete with 0.10.0) | every 0.10 handoff |

## Release 0.16

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [019a One transition, one write; a creation whole or absent](./019a-one-transition-one-write/implementation-handoff.md) | [RFC 019](../done/019-the-contract-kept.md) | — |
| 2 | [019a-2 After review: one write per verb that ends pending work (`reject`, a revoke, `task cancel`)](./019a-one-transition-one-write/implementation-handoff.md#after-review-019a-2) | RFC 019 | 019a |
| 3 | [019a-3 After review: the request asked again in one write; a cancel withdraws its question, gives a true reason and counts its steps; the stuck task's view](./019a-one-transition-one-write/implementation-handoff.md#after-review-019a-3) | RFC 019 | 019a-2 |
| 4 | [019a-4 After review: two tests (an unreadable approval silences `task show`'s line; a withdrawn question's time)](./019a-one-transition-one-write/implementation-handoff.md#after-review-019a-4-tests-only) | RFC 019 | 019a-3 |
| 5 | [019b The stop signal says what is true; a model change is told to whoever follows](./019b-the-stop-signal-and-the-model-change/implementation-handoff.md) | RFC 019 | 019a |
| 6 | [019b-2 After review: a prune stops at the first signal; a grant says the pause that follows; the follower's notice tested](./019b-the-stop-signal-and-the-model-change/implementation-handoff.md#after-review-019b-2-a-prune-stops-at-the-first-signal-a-grant-says-the-pause-that-follows) | RFC 019 | 019b |
| 7 | [019c One way to mark a block; every command shown working](./019c-every-command-shown-working/implementation-handoff.md) | RFC 019 | 019b |
| 8 | [019c-8 After review: the stack's fixes (a grant that widens, the interpreter's file in the reader's terms, the page runner in its own job, the pause's window, a Windows test that meets a log line)](./019c-every-command-shown-working/implementation-handoff.md#after-review-019c-8-the-stacks-fixes-before-it-lands) | RFC 019 | 019c |
| 9 | [019c-9 After review: four small points (the reason a revoke withdraws a request, the page runner only in its own job by a rule, a Windows read of an error, the mdbook version the reader matches)](./019c-every-command-shown-working/implementation-handoff.md#after-review-019c-9-four-small-points-after-the-stack-landed) | RFC 019 | 019c-8 |
| 10 | [019h A decision names what it answers (an approve or a reject bound to the card or the plan it answers)](./019h-a-decision-names-what-it-answers/implementation-handoff.md) | RFC 019 (Amendment 1) | — |
| 11 | [019h-2 After review: a key that decided nothing says so; a name of the other kind is `state`; `revoke`'s short prefix](./019h-a-decision-names-what-it-answers/implementation-handoff.md#after-review-019h-2-a-key-that-decided-nothing-says-so-a-name-of-the-other-kind-is-state) | RFC 019 (Amendment 1) | 019h |
| 12 | [019d A real model on CI, three platforms (llama.cpp and Ollama, a small model pinned by hash; the book's model blocks run)](./019d-a-real-model-on-ci/implementation-handoff.md) | RFC 019 | 019c |
| 13 | [019d-2 After review: the model job's cache within the repository's limit; a download that resumes (before #333 lands)](./019d-a-real-model-on-ci/implementation-handoff.md#after-review-019d-2-the-cache-within-its-limit-a-download-that-resumes-before-333-lands) | RFC 019 | 019d |
| 14 | [019d-3 After landing: main's caches within the limit (package and the book jobs read check's Rust cache)](./019d-a-real-model-on-ci/implementation-handoff.md#after-landing-019d-3-mains-caches-within-the-limit) | RFC 019 | 019d |
| 15 | [019e The contract written down: its page, `conflict`'s `with`, the vocabulary fields, the stale marks, the removals](./019e-the-contract-written-down/implementation-handoff.md) | RFC 019 decision 7 | 019d |
| 16 | [019e-2 After review: the environment the contract names; one `--json` row per command](./019e-the-contract-written-down/implementation-handoff.md#after-review-019e-2-the-environment-the-contract-names-one-row-per-command) | RFC 019 decision 7 | 019e |
| 17 | [019e-3 After review: the five variables of the audit named (on #336, before it lands)](./019e-the-contract-written-down/implementation-handoff.md#after-review-019e-3-the-five-variables-named-on-336-before-it-lands) | RFC 019 decision 7 | 019e-2 |
| 18 | [019f The compatibility policy: every public Rust item hidden, with a guard; the exact internal pins; the policy on the contract's page](./019f-the-policy-and-the-hidden-items/implementation-handoff.md) | RFC 019 decision 8 (Amendment 2) | 019e |
| 19 | [019f-2 After review: the crates' last sentence, "not covered" defined for both reasons, a macro exported through `cfg_attr`, the CHANGELOG's three stale words (on #337, before it lands)](./019f-the-policy-and-the-hidden-items/implementation-handoff.md#after-review-019f-2-four-small-corrections-on-337-before-it-lands) | RFC 019 decision 8 (Amendment 2) | 019f |
| 20 | [019g The refresh (`cargo update`; Wasmtime on its long-term-support line, 48.0.x; rmcp 3.17 and chrono gone), the in-process deadline test timed after the compile, the decisions re-read, the candidate at 0.16.0 and its dry run for the walk, release 0.16.0 with the contract frozen](./019g-release-0.16.0/implementation-handoff.md) | RFC 019 decision 9 (Amendment 3) | 019f |
| 21 | [019g-2 After review: the rmcp race fix held by tests by state at each of its three places, the request where the owner relays it, Part B rebased (on #338, before it lands)](./019g-release-0.16.0/implementation-handoff.md#after-review-019g-2-on-part-a-before-it-lands) | RFC 019 decision 9 (Amendment 3) | 019g |
| 22 | [019g-3 After the walk: Getting started says that a first task may show no card; the pins test's pipe race (on #338, with 019g-2)](./019g-release-0.16.0/implementation-handoff.md#after-the-walk-019g-3-on-part-a-with-019g-2-before-it-lands) | RFC 019 decision 9 | 019g-2 |
| 23 | [019g-4 After review of 019g-2 and 019g-3: the `check` job's limit is 90 minutes; one word of Getting started (on #338, before it lands)](./019g-release-0.16.0/implementation-handoff.md#after-review-of-019g-2-and-019g-3-019g-4-on-part-a-before-it-lands) | RFC 019 decision 9 | 019g-3 |
| 24 | [019g-5 After the landing: the workspace Clippy-clean on Rust 1.101.0 (before the tag)](./019g-release-0.16.0/implementation-handoff.md#after-the-landing-019g-5-before-the-tag) | RFC 019 decision 9 | 019g-4 |

## Release 0.17.2 (RFC 021 Amendment 3, RFC 022)

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [021e The pages made true again (the points Amendment 3 decides: `promote` retired, one ceiling, a tool server runs with your rights, the start's order, sentences the code outgrew, two records restored, the contract's default, a release cut and published; the rules and facts the rewrite lost; the JSON shapes of a pending approval; every other page corrected)](./021e-the-pages-made-true-again/implementation-handoff.md) | [RFC 021](../done/021-the-documentation.md) Amendment 3 | none |
| 2 | [021f The checks that would have caught it (the JSON table against the grammar, the book's TOML parsed, the code's citations, the environment list both ways, `--strict`, the limits, keys, reasons and macOS lists against the code, two missing tests, three groups of requirements read clause by clause)](./021f-the-checks-that-would-have-caught-it/implementation-handoff.md) | RFC 021 Amendment 3 | beside 021e |
| 3 | [022a The approval card says what it changed, and what the dependency step reaches](./022a-the-card-says-what-it-changed-and-what-the-step-reaches/implementation-handoff.md) | [RFC 022](../accepted/022-the-program-held-to-its-decisions.md) decisions 1, 2 | none |
| 4 | [022b The runtime held to its decisions (`promote` retired, a written list named as replacing, the resumption notice, the model's time limit, the workspace's limits at the boundary, a newer store's error kind, omitted links said, the consistency check's rows, a reversal's link chain; after the owner's answers, what the model reads from your files loses only tag characters, and a running task under an edited profile is said; after the owner's second answers, the links left out said to the model and to you, and the budget row kept by every writer)](./022b-the-runtime-held-to-its-decisions/implementation-handoff.md) | RFC 022 decisions 3 to 11, Amendments 1 and 2 | 022a (the CHANGELOG) |
| 5 | [022c The platforms held to their decisions (block sharing said where it is used, Windows profiles cleaned up, a host tool's tree ended with its runtime, clause F reported by what it lacks)](./022c-the-platforms-held-to-their-decisions/implementation-handoff.md) | RFC 022 decisions 12 to 15 | none |
| 6 | [022d Four costs measured, for the owner to decide (snapshot coverage, confining a tool server, a snapshot around the dependency step, cloning on macOS and Windows)](./022d-four-costs-measured/implementation-handoff.md) | RFC 022 decision 16 | none |

## Release 0.17.1 (RFC 021)

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [021a The pages for users and the reference (the book in four parts; the command line and the configuration reshaped; a page for your model; history and the words of the work out; one home per fact; every finding of the audit's slices A to E settled by the code)](./021a-the-pages-for-users-and-the-reference/implementation-handoff.md) | [RFC 021](../done/021-the-documentation.md) decisions 1 to 6 and 10 | none |
| 2 | [021c The root files, the policy's words and the packages (ROADMAP in one screen; the CHANGELOG's links; CONTRIBUTING's rules of writing; the policy as it holds now, with no "from 1.0.0"; a README and the license files in the crates; three code comments and one help text)](./021c-the-root-files-and-the-packages/implementation-handoff.md) | RFC 021 decisions 2, 10 to 13 | none (beside 021a) |
| 3 | [021b The design pages and the reports (semantic line breaks first, the rendered text unchanged; external design cut to its rules, its section numbers kept; requirements without milestones or history, with a feature index; architecture as the entry; Landing and releasing; the threat register's log on its own page; repository guards one section per job; the reports dated, with an index and Baseline and milestones; the check of rule 11)](./021b-the-design-pages-and-the-reports/implementation-handoff.md) | RFC 021 decisions 2, 7, 8 and 10, Amendment 1 | 021a, 021c |
| 4 | [021d The worker named where it is missing (the glossary and Install say what the worker runs; a missing `mimlys-worker` named with its path and what to do; text only, no card line and no refusal)](./021d-the-worker-named-where-it-is-missing/implementation-handoff.md) | RFC 021 Amendment 2 | none |

## Release 0.17 (RFC 020)

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [020a The dependencies, moved unless a covered part would change (toml stays; similar only with its diffs unchanged; reqwest 0.13 keeps ring, the built-in roots and today's proxies)](./020a-the-dependencies/implementation-handoff.md) | [RFC 020](../done/020-current-dependencies-and-the-panic-rule.md) | — |
| 2 | [020a-2 After review: jiff with the range of an instant held by mimlys; reqwest 0.13 with mimlys's own TLS configuration (ring, the built-in roots, HTTP/1.1); the CHANGELOG's line](./020a-the-dependencies/implementation-handoff.md#after-review-020a-2-jiff-with-a-guard-reqwest-013-the-changelogs-line) | RFC 020 decision 1 | 020a |
| 3 | [020b One rule for a panic (the reading first), `daemon_model_notice` on Windows, the real rypsok on CI](./020b-the-panic-rule-and-two-paths/implementation-handoff.md) | RFC 020 decisions 2 and 3 | 020a |
| 4 | [020b-2 After review: the panic rule delivered (two lock helpers and one containment, the hook ends any other panic, a check script), RFC 020 Amendment 1, external design §20.1](./020b-the-panic-rule-and-two-paths/implementation-handoff.md#after-review-020b-2-the-panic-rule-delivered) | RFC 020 decision 2, Amendment 1 | 020b |
| 5 | [020b-3 After review: the rule's last gaps (every lock field says its class and the check script holds it; a panic in a payload's destructor contained; `try_lock`, `get_mut`, `into_inner` refused; a sleeper length per test)](./020b-the-panic-rule-and-two-paths/implementation-handoff.md#after-review-020b-3-the-rules-last-gaps) | RFC 020 decision 2, Amendment 1 | 020b-2 |
| 6 | [020b-4 After review: the ending's two lines written whole in the daemon's log (one write; a test without a race)](./020b-the-panic-rule-and-two-paths/implementation-handoff.md#after-review-020b-4-the-endings-two-lines-written-whole) | RFC 020 decision 2, Amendment 1 | 020b-3 |
| 7 | [020c-2 A definition change that no boundary saw (`m5_pinning_breaks_visibly` failed once on the 0.17.0 candidate's CI): reproduce, find the cause, fix it; the release of 0.17.0 waits for it](./020c-2-a-definition-change-no-boundary-saw/implementation-handoff.md) | RFC 020 decision 4; REQ-MCP-002, THR-25 | 020b-4 |
| 8 | [020c-3 The task's pins in every process (a task resumed in a new process was shown, and could call, a changed definition; a server gone before the first boundary; `tool.unpinned` once across processes); the release of 0.17.0 waits for it](./020c-3-the-tasks-pins-in-every-process/implementation-handoff.md) | RFC 020 decision 4; REQ-MCP-002, THR-25 | 020c-2 |
| 9 | [020e The follower test without a race (test (e) of the panic rule decides by state, not by the order of the daemon's threads; both of the client's true outcomes covered)](./020e-the-follower-test-without-a-race/implementation-handoff.md) | [RFC 020](../done/020-current-dependencies-and-the-panic-rule.md) decision 2, Amendment 1 | none |
| 10 | [020f Two panic-rule tests without a race on Windows ((e2) decides by what holds on both orders of the daemon's threads; the helper waits out a daemon that ends; `daemon status` unchanged, its one look a question)](./020f-two-panic-rule-tests-on-windows/implementation-handoff.md) | RFC 020 decision 2, Amendment 1 | 020e |

## Release 0.15

The first hour (ROADMAP, "Release 0.15"; RFC 018). Each later handoff is written when its turn comes.

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [018a Words that are true: error kinds, messages, `status`'s headline, `--help`](./018a-words-that-are-true/implementation-handoff.md) | RFC 018 | — |
| 2 | [009j One wait for an unanswering server whatever the order of its notice; a redaction test that matched an id](./009j-one-wait-whatever-the-order/implementation-handoff.md) | RFC 009 (handoff 009h item 7) | — |
| 3 | [018b `mimlys demo` and `mimlys init`](./018b-demo-and-init/implementation-handoff.md) | RFC 018 | 018a |
| 4 | [018b-4 After review: the look sends no completion, the card's reject follows `on_reject`, kept demos listed](./018b-demo-and-init/implementation-handoff.md#after-review-018b-4) | RFC 018 | 018b |
| 5 | [018b-5 After review: `stopped`, `task show`'s card tested, a daemon test's race](./018b-demo-and-init/implementation-handoff.md#after-review-018b-5) | RFC 018 | 018b-4 |
| 6 | [018b-6 After review: the card for a profile the configuration no longer has](./018b-demo-and-init/implementation-handoff.md#after-review-018b-6) | RFC 018 | 018b-5 |
| 7 | [018c The release archives](./018c-release-archives/implementation-handoff.md) | RFC 018 | — |
| 8 | [018c-2 After review: an exact compiler, a static C runtime on Windows, macOS 11, the glibc floor checked, one attestation, a tampered tag](./018c-release-archives/implementation-handoff.md#after-review-018c-2) | RFC 018 | 018c |
| 9 | [018d The book, published and rewritten for a newcomer](./018d-the-book/implementation-handoff.md) | RFC 018 | 018c |
| 10 | [018d-4 After review: a release rebuilds the book by dispatch, mdbook with no cache, the block check's refusals tested, links checked](./018d-the-book/implementation-handoff.md#after-review-018d-4) | RFC 018 | 018d |
| 11 | [018d-5 After review: the block check admits a list of languages; structural fixtures](./018d-the-book/implementation-handoff.md#after-review-018d-5) | RFC 018 | 018d-4 |
| 12 | [018e The project's face: SECURITY.md, CONTRIBUTING.md under the DCO, the sign-off check, the templates](./018e-the-projects-face/implementation-handoff.md) | RFC 018 | — |
| 13 | [018d-6 After review: fixtures for `<pre>` with attributes and a spaced thematic break](./018d-the-book/implementation-handoff.md#after-review-018d-6) | RFC 018 | 018d-5 |
| 14 | [018e-2 After review: a question form; updating a branch without a merge commit](./018e-the-projects-face/implementation-handoff.md#after-review-018e-2) | RFC 018 | 018e |
| 15 | [018g The daemon's socket appears whole (a defect found on `main`)](./018g-the-socket-appears-whole/implementation-handoff.md) | REQ-SEC-016 | — |
| 16 | [018b-7 After review: no decision sets a task running whose profile is gone; the served approve returns](./018b-demo-and-init/implementation-handoff.md#after-review-018b-7) | RFC 018 | 018b-6 |
| 17 | [018g-2 After review: a dead socket removed under the store's lock; the daemon's removal tested; daemon stop tells the truth; a peer that closed read alike on macOS](./018g-the-socket-appears-whole/implementation-handoff.md#after-review-018g-2) | REQ-SEC-016 | 018g |
| 18 | [018d-7 After review: a command the same in both shells shown once, twins labelled with their platform](./018d-the-book/implementation-handoff.md#after-review-018d-7) | RFC 018 | 018d-6 |
| 19 | [018d-8 After review: one command shown once, a label over its own block, ASCII commands, the platform word last](./018d-the-book/implementation-handoff.md#after-review-018d-8) | RFC 018 | 018d-7 |
| 20 | [018g-3 After review: a daemon that finds a daemon holding the store exits at once; `daemon stop` has one bound; a daemon met while it ends is no failure](./018g-the-socket-appears-whole/implementation-handoff.md#after-review-018g-3) | REQ-CLI-008 | 018g-2 |
| 21 | [018g-4 After review: measured side by side; the record goes last; reports never wait; a command says whether it acted](./018g-the-socket-appears-whole/implementation-handoff.md#after-review-018g-4) | REQ-CLI-008 | 018g-3 |
| 22 | [018b-8 After review: every follower answered; daemon stop names a stalled task; two findings explained](./018b-demo-and-init/implementation-handoff.md#after-review-018b-8) | RFC 018 | 018b-7 |
| 23 | [018b-9 After review: daemon status names the stalled tasks; daemon restart's output read](./018b-demo-and-init/implementation-handoff.md#after-review-018b-9) | RFC 018 | 018b-8 |
| 24 | [018b-10 After review: daemon restart says what its start made of a stalled task](./018b-demo-and-init/implementation-handoff.md#after-review-018b-10) | RFC 018 | 018b-9 |
| 25 | [018b-11 After review: a stalled task holds no place; a daemon drives what its recovery set running](./018b-demo-and-init/implementation-handoff.md#after-review-018b-11) | RFC 018, REQ-SCHED-001 | 018b-10 |
| 26 | [018b-12 After review: a waiting task is at its boundary; a decision waits for the place; auto_resume is a daemon's](./018b-demo-and-init/implementation-handoff.md#after-review-018b-12) | RFC 018, REQ-SCHED-001 | 018b-11 |
| 27 | [018b-13 After review: no task that is not running is marked; the idle-exit race shown gone](./018b-demo-and-init/implementation-handoff.md#after-review-018b-13) | RFC 018 | 018b-12 |
| 28 | [018f Release candidate 0.15.0: the floors step fails closed, `0.15.0-rc.1` then `0.15.0`, the walk-through before the tag](./018f-release-0.15.0/implementation-handoff.md) | RFC 018 | 018a to 018e, 018g |
| 29 | [018f-2 After review: the floors step says why it fails; going back in the Upgrading section; the daemon refusal with real versions](./018f-release-0.15.0/implementation-handoff.md#after-review-018f-2) | RFC 018 | 018f |
| 30 | [018f-3 After review: Part B (`0.15.0`) prepared; the macOS floor says when the file was not read](./018f-release-0.15.0/implementation-handoff.md#after-review-018f-3) | RFC 018 | 018f-2 |
| 31 | [018f-4 After review: a start that cannot tell who holds the store waits instead of failing](./018f-release-0.15.0/implementation-handoff.md#after-review-018f-4-before-part-b-lands) | RFC 018, REQ-CLI-008 | 018f-3 |
| 32 | [018f-5 After review: every reader of the holder waits on "cannot tell"; the record goes with the lock](./018f-release-0.15.0/implementation-handoff.md#after-review-018f-5-before-part-b-lands) | RFC 018, REQ-CLI-008, REQ-PERS-013 | 018f-4 |
| 33 | [018f-6 After review: the walk-through's entries (the model's file names, the overlapping-scope refusal, promote's line, the model's questions, PATH on Linux)](./018f-release-0.15.0/implementation-handoff.md#after-review-018f-6-the-walk-throughs-entries-before-part-b-lands) | RFC 018, REQ-TASK-012, CLR-13 | 018f-5 |

## Release 0.14

The local daemon (ROADMAP, "Release 0.14"; RFC 014 with its Amendment 1). Each later handoff is written when its turn comes.

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [014a What a long-lived process needs](./014a-long-lived-process/implementation-handoff.md) | RFC 014 | — |
| 2 | [014b The control API: requests and responses, one handler, the driver and the follower](./014b-control-api/implementation-handoff.md) | RFC 014 | 014a |
| 3 | [014c The daemon on Linux and macOS](./014c-daemon-unix/implementation-handoff.md) | RFC 014 | 014a, 014b |
| 4 | [014d The daemon on Windows, on-demand start, and the book's page](./014d-daemon-windows-on-demand/implementation-handoff.md) | RFC 014 | 014c |
| 5 | [014e Release candidate 0.14.0](./014e-release-0.14.0/implementation-handoff.md) | RFC 014 (complete with 0.14.0) | every 0.14 handoff |

## Release 0.13

Adaptive effort, part one (ROADMAP, "Release 0.13"; RFC 015 with its Amendment 1). Each later handoff is written when its turn comes.

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [015a Several backends, locality that is checked, and the fitness probe](./015a-backends-and-the-probe/implementation-handoff.md) | RFC 015 | — |
| 2 | [004e Readers that tolerate a newer release's records; output to a closed pipe](./004e-readers-of-newer-records/implementation-handoff.md) | RFC 004, RFC 010 | — |
| 3 | [015b Plan first: a plan shown and approved before anything acts](./015b-plan-first/implementation-handoff.md) | RFC 015 | — |
| 4 | [015-0 The M8 measurements: levels, the swap, and the probe](./015-0-m8-measurements/implementation-handoff.md) | RFC 015 | 015a (the probe) |
| 5 | [015c Effort levels: a budget per task, on the backend it names](./015c-effort-levels/implementation-handoff.md) | RFC 015 | 015a, 015-0 |
| 6 | [013f The registry's tests under load](./013f-registry-tests-under-load/implementation-handoff.md) | RFC 013 | — |
| 7 | [015d Release candidate 0.13.0](./015d-release-0.13.0/implementation-handoff.md) | RFC 015 (part one complete with 0.13.0) | every 0.13 handoff, 013f |

## Release 0.12

The user's copies, then operation on one machine (ROADMAP, "Release 0.12"). Each later handoff is written when its turn comes.

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [004d The user's copies](./004d-the-users-copies/implementation-handoff.md) | RFC 004, RFC 010 | — |
| 2 | [013d-0 The operation theme's measurements](./013d-0-operation-measurements/implementation-handoff.md) | RFC 013 | — |
| 3 | [013d Operation on one machine, part two](./013d-operation-on-one-machine/implementation-handoff.md) | RFC 013 | 2 |
| 4 | [013e Release candidate 0.12.0](./013e-release-0.12.0/implementation-handoff.md) | — | 1 to 3 |

## Release 0.11

The audit's remainder, in three phases (ROADMAP, "Release 0.11"). Each later handoff is written when its turn comes.

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [011n Windows and confinement: the small fixes](./011n-windows-and-confinement-small/implementation-handoff.md) | RFC 011 | — |
| 2 | [009h MCP and context: the small fixes](./009h-mcp-and-context-small/implementation-handoff.md) | RFC 009 | — |
| 3 | [006c The workspace: restore verifies first, the walk sees everything, modes are kept](./006c-workspace-0.11/implementation-handoff.md) | RFC 006 | — |
| 4 | [010f The start gate: a stop signal and an action's start are one step](./010f-start-gate/implementation-handoff.md) | RFC 010 | — |
| 5 | [009i What reaches the model is bounded as a whole](./009i-what-reaches-the-model/implementation-handoff.md) | RFC 009 | — |
| 6 | [011o Windows: a host tool reaches only its own task](./011o-windows-task-isolation/implementation-handoff.md) | RFC 011 | — |
| 7 | [011p macOS: the tree is swept from outside the sandbox](./011p-macos-sweep-outside/implementation-handoff.md) | RFC 011 | — |
| 8 | [013c Release candidate 0.11.0 (part 1: four fixes; part 2: the candidate)](./013c-release-0.11.0/implementation-handoff.md) | — | 1 to 7 |

## Milestone M5

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [009 The MCP client, rypsok as the first external tool server](./009-mcp-client-and-tool-pinning/implementation-handoff.md) | [RFC 009](../done/009-mcp-client-and-tool-pinning.md) | 001–008, 010 |

## Milestones M6a–M6c

| Order | Handoff | RFC | Depends on |
|---|---|---|---|
| 1 | [011a The Linux backend and host tools](./011a-confinement-linux/implementation-handoff.md) | [RFC 011](../done/011-confinement-backends.md) | 001–010 |
| 2 | [011b The Windows backend](./011b-confinement-windows/implementation-handoff.md) | RFC 011 §3, §7 | 011a |
| 3 | [011d Linux hardening and read-set hygiene (0.7.1)](./011d-linux-hardening/implementation-handoff.md) | RFC 011 Amendment 1 | 011a, 011b |
| 4 | [011c The macOS backend](./011c-confinement-macos/implementation-handoff.md) | RFC 011 §4, §5 | 011a, 011d |
| 5 | [011e Windows: removing every trace before an uninstall (0.8)](./011e-windows-cleanup/implementation-handoff.md) | RFC 011 §7 | 011b, 011d |
| 6 | [011f Windows: the permission lock fails closed (0.8)](./011f-windows-permission-lock/implementation-handoff.md) | RFC 011 §7; D1 | 011b, 011e |
| 7 | [011g The descendant-walk test must not walk the test process (0.8)](./011g-walk-test-isolation/implementation-handoff.md) | RFC 011; `main`'s CI after 011c-6 | 011c |
| 8 | [011h Release candidate 0.8.0](./011h-release-0.8.0/implementation-handoff.md) | RFC 011 (complete with 0.8.0) | every 0.8 handoff |

Common rules for every handoff:

- The specifications are the source of truth: `docs/src/maintainers/requirements.md` (REQ ids), `external-design.md` (ED §), `limits-and-defaults.md` (LIM ids), `glossary.md`. Tests validate the specification, not the code; every test that verifies a `T` requirement names it in its name or doc comment (REQ-TEST-001), for example `req_task_002_illegal_transition_is_refused`.
- Rust 2024, Rust 2018+ module style (`foo.rs` plus `foo/`), tests in `src/<mod>/tests.rs` (REQ-ENG-003), `unsafe` forbidden (REQ-ENG-001), no I/O or protocol dependency in `mimlys-core` (REQ-ARCH-002; `scripts/check-core-deps.sh`).
- Every number comes from the limits register as a named constant with the `LIM-` id in its doc comment; nothing is hard-coded twice.
- Fixed vocabularies are Rust enums with `serde` renames in snake_case (CLR-6). An unknown value is an error on input from outside the store (the configuration, the model's reply, a tool's result); a record that a newer release of mimlys wrote is read with the unknown value kept by name and marked, never failing the read (REQ-MAIN-006, external design §22; from 0.13).
- A design defect found while implementing goes back as a question in the review request, not as a local redesign (project rules).
- **The owner's limit for the development machine** (the reviews of 015-0 to 014b-7). Every build and test runs at nice 19 on the cores you are given, under the thermal guard:
  - **read the temperature in a command of its own** before each chunk; above 85 °C, wait until 80 °C or lower;
  - **`nice -n` is relative:** a shell that already runs at −4 gives 15 for `nice -n 19`. Use `nice -n 40`, which the system clamps to 19, whatever the shell's own niceness;
  - **never pause a test's process:** a test with a wall-clock bound would fail for the pause, not for the product.
- **No open useless PRs, and no useless branches** (the owner's rule of 2026-11-26). A PR is closed, and its branch deleted, as soon as its role is finished, by the architect or by the dev team. They are never left for the owner.
  - **Finished means:** its work is on `main`, a fast-forward, a squash or a cherry-pick; or it was a throwaway (a mutation, a diagnosis, a stress run) whose result is recorded; or it was superseded.
  - **The architect** closes the PRs it lands, and deletes their branches, at the landing. It checks first that the work is on `main`, and archives the heads in `.git-exclude/archive/`.
  - **The dev team** closes its own throwaway and superseded PRs, and deletes their branches, when their result is in the request. It removes its local worktree and branch when the PR is closed. A worktree with uncommitted work is committed first, or kept with the reason said in the request.
  - **The request names what is still open,** and why, so that nothing stays open without a reason.
- The review request goes to `.git-exclude/review-requests/<id>-<topic>/README.md` (the dev team's outbox; the architect's review comes back under `.git-exclude/reviewed/<id>-<topic>/`), with an entry point that cites the RFC, the handoff, and the REQ ids and ED sections implemented, so a reviewer who did not design the feature can check conformance.
