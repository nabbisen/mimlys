# RFC 021 — The documentation: true, plain, one home per fact

**Status.** Implemented in 0.17.1 (2026-12-31). Accepted 2026-12-30, on the owner's requests: 2026-12-29, "refinement and housekeeping" of the documentation; 2026-12-30, "Audit the documentation carefully for refinement plus housekeeping. Restructuring partially or wholly is allowed." It takes over RFC 020 Amendment 3 (the decisions on the dev team's audit) and its handoff 020d, which became 021a before any work on it began. The architect's audit is `.git-exclude/reviewed/documentation-restructure/README.md`; the dev team's is `.git-exclude/review-requests/documentation-audit/README.md`.
**Touches.** Every page of the book (`docs/src/`, five pages added), `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `ROADMAP.md`, `CHANGELOG.md`, `rfcs/README.md`; the tests and scripts that read a page, only in what they parse; one new check (decision 2, rule 11); the crates' packages (a README for `mimlys`, the license files in each); three code comments and one help text. **What the program does does not change.**
**Release.** Implemented in 0.17.1 (2026-12-31, the owner's Go: "Yes."), handoffs 021a to 021d. The book's root is the latest release's book, so the changes reach it with 0.17.1. **Amendment 1** (2026-12-30, at the review of 021a and 021c): one sentence of decision 10 corrected by the code; five points 021a found settled. **Amendment 3** (2026-12-31, the owner's audit of the whole documentation): handoffs 021e and 021f, for 0.17.2; what the program must change is [RFC 022](../accepted/022-the-program-held-to-its-decisions.md)'s.

## Summary

The book is long, mostly true, and hard to use. Two audits found the same three things from two sides:

- **It is not always true.** 275 findings against the code of 0.17.0, 121 of them certain.
- **It is not plain.** Reference pages hold paragraphs in table cells, history ("from 0.15") in the middle of what a command does, and the words of the work that built it (handoffs, milestones, amendments) in the pages a user reads.
- **A fact has several homes, and the copies drift.** The configuration sample, the command line, the daemon, the contract and the way back to an older release are each written two to five times.

This RFC makes the book say what the program does, once, in the place a reader looks for it, and in a shape that can be read. It adds nothing to the program and changes nothing in it.

## Motivation

Measured on `main` at 0.17.0 (`34e9391`):

- **Size.** The book is about 125 000 words. External design alone is 40 800; the requirements 16 700; the command-line reference 13 400, in 429 lines, one cell of 5 658 characters; repository guards 7 950 words in 115 lines.
- **Truth.** The dev team's audit (275 findings; the architect re-checked nine against the code, and eight held as written while the ninth needed no change). RFC 020 Amendment 3 decided the findings that needed a decision; those decisions are this RFC's decision 10, unchanged.
- **Form.** The architect's audit (`.git-exclude/reviewed/documentation-restructure/README.md`) and two independent readings it commissioned: a map of the facts with more than one home, and a reading of the maintainers' pages by the kind of text they hold.
- **1.0.** The pages speak of 1.0 as coming: "1.0.0, when it comes, follows with no change", "until 1.0", "the release that prepares 1.0", "Baseline 1.0", "in v1". **There is no plan for 1.0** (the owner, 2026-12-30: "There is no plan to upgrade to v1 for now. It requires my clear confirmation."). The compatibility policy is written for after 1.0.0, so what holds now must be read between its lines.
- **Housekeeping.** Two RFCs sat in `accepted/` with nothing left to deliver (015, whose part two was never scheduled; 020, complete in 0.17.0). The published crates carry no README, and no copy of the license or of NOTICE.

## Decision

### 1. The code is the truth, and nothing else changes

- **The code of the latest release is the truth.** Where a page and the code differ, the page changes. If the code looks wrong instead, the work stops on that point, says so in its request, and leaves the code.
- **Documentation only.** Code changes only where its own text is wrong (decision 10, the last item) and where a test or a script reads a page (decision 4): such a test changes what it parses, never what it requires, and a mutation shows that it still fails when the fact it holds is broken.
- **Move, never lose.** A fact taken out of one page is found in its one home afterwards. Each request lists every move: from where, to where.

### 2. How the documentation is written

These rules go into `CONTRIBUTING.md`, under "Writing the documentation", which becomes their one home. Every later change to the book follows them.

1. **A page describes the release it is built with.** The book is published per release (its root is the latest release's, `/dev/` is `main`'s), so a page carries no history: no "from 0.15", "since 0.16", "before 0.12", "today", "now", "no longer". What changed, and when, is in `CHANGELOG.md`; what a person upgrading must do is in `upgrading.md`. Those two pages are the only homes of history.
2. **One home per fact.** What a user does and sees is in the pages for users and the reference; a rule the program must keep ("shall") is in the requirements; how it works inside, with no face a user sees, is in the external design; a number with an id is in the limits register; a threat is in the threat register. Every other place that needs the fact links to its home, in one line.
3. **A guide says what you do and what you see.** Exact edge cases are in the reference page that owns them, and the guide links there.
4. **Shapes that can be read.** A paragraph says one thing (about 120 words at most). A table cell holds a phrase or a sentence (about 40 words at most); more is a section of its own. A reference entry has the same parts in the same order as its neighbours.
5. **No words of the work.** Outside `rfcs/` and the dated reports, no page names a handoff, a review, an audit id, a milestone (M1 … M11), a run label ("run B", "S2"), an amendment's date, "the owner", "the architect" or "the lead". A requirement or a design section may cite the RFC that decided it, as a link, for its reasons.
6. **No path a clone does not have.** No tracked page names `.git-exclude/` or "the owner's archive". The RFCs and handoffs are records of the work and may.
7. **No published address breaks.** A page keeps its file, and so its URL. The table of contents (`SUMMARY.md`) moves a page between parts without moving its file. A page that is split keeps its file for the part its links point at.
8. **A limit is given as its value.** A page for users writes "at most 22 steps", and may follow it with the id, linked to the register. A message that prints an id is quoted as printed.
9. **1.0 is not a promise.** A page states what holds for the release it describes. It does not say what 1.0 will bring, and it does not say "until 1.0", "before 1.0" or "in v1". Only `ROADMAP.md` names 1.0, to say that it is not planned.
10. **Semantic line breaks in the design pages.** In `docs/src/maintainers/` (the reports excepted), a line holds one sentence, or one clause of a long one, so that a change of a word is a change of a line. The rendered book does not change.
11. **A check keeps rules 1, 5, 6 and 9.** A script in `scripts/` (run by the `rules` job, with fixtures that make it fail as the other checks have) refuses, in every page of the book but `upgrading.md` and the records (the reports, Baseline and milestones, Threat reviews), and in `README.md`, `CONTRIBUTING.md` and `SECURITY.md`: a release aside (`from 0.N`, `since 0.N`, `before 0.N`, `until 0.N`, `as of 0.N`), a handoff id, `handoff`, `Amendment N`, "the owner", "the architect", "the lead", `.git-exclude`, "owner's archive", `in v1`, `until 1.0`, `Baseline 1.0`. A line it must accept (a command that prints such words, quoted) is named in an allow-list with its reason, as `req-test-map.txt` names its lines.
12. **The status line of a living page** (the requirements, the external design, the registers, the glossary, the architecture, repository guards): "**Status:** a living document: it describes the latest release; what changed when is in the CHANGELOG. First baseline 2026-10-02."

### 3. The book's parts

The table of contents becomes four parts. No file moves (rule 7); five pages are new.

- **Using mimlys:** Getting started; Install; **Your model** (new: `docs/src/model.md`, decision 5); What mimlys may do to your machine; How a task runs; Running several tasks; Running mimlys as a daemon; Storage; When something goes wrong; Upgrading; Uninstalling; Words used in this book.
- **Reference:** Command line; Configuration; Decisions, tools and observations; External tools: rypsok; Host tools; **The contract** (its file stays `maintainers/contract.md`: the contract is a promise to users and to scripts, and the reference is where they look).
- **Design** (for maintainers): Architecture; Requirements; External design; Limits and defaults; Threat register, with **Threat reviews** as its child (new: `maintainers/threat-reviews.md`); Repository guards; **Landing and releasing** (new: `maintainers/releasing.md`); Glossary.
- **Reports:** an index page (new: `maintainers/reports.md`), with the six reports and **Baseline and milestones** (new: `maintainers/milestones.md`) as its children (decisions 7 and 8).

The introduction names the four parts, and `README.md`'s "Read on" follows them.

### 4. The command-line reference

`reference/cli.md` keeps its file, its "JSON output" table and its "any error" line in their present form: tests read them (`contract_page.rs`, `error_kinds_list.rs`).

- **At the top:** what one command does with the store (the lock, the readers), the global options, the exit codes (0, 1, 2 covered; 101 for a defect of mimlys's own, not covered), and how a `<task>` and a duration are written. Each in a short paragraph or list.
- **One index table:** each command, its synopsis, one line of what it does, and its example's link. Every cell is short. `book_guard.rs` reads this table, as it reads today's.
- **Then one section per command** (or per group: `task …`, `daemon …`, `toolchain …`, `interpreters …`, `rollback …`), each with the same parts in the same order: synopsis; what it does; its options, as a list; what it prints, in text and with `--json` (a link to its row of "JSON output"); its refusals, with their error kind. Today's cells become these sections. Nothing in them is lost (decision 1).
- **The prompts and the signals** sections stay, shortened by rules 1 and 4.

### 5. The configuration reference, and a page for your model

- **`reference/configuration.md`** keeps the annotated sample at its top, and gives every section of the file a table: key, type, default, what it means, and its range (or a link to its limit). The guides that are about the file stay, short: several backends, effort levels, profiles, host tools, external tools, interpreters, logs.
- **"A local model", "The decision transport" and "Is this model appropriate?"** move to the new page **Your model** (`docs/src/model.md`), under Using mimlys: which engines, which model was measured and what CI runs (decision 10), the context an engine needs, the Modelfile, how the decision reaches mimlys, and what `model probe` measures. Getting started's step 5 links there. The configuration page keeps one line and a link for each.

### 6. The guides

How a task runs, Running several tasks, Running mimlys as a daemon, Storage, When something goes wrong, Upgrading and Uninstalling follow rules 1, 3 and 4.

- **Edge cases move to their home** (rule 3; decision 1's list of moves): for example, how a task's whole output is kept and cut, which How a task runs explains at length, is the reference's (`task output` in the command line).
- **The examples of How a task runs** stay as they are: they are tested.
- **Upgrading** keeps a section per release, newest first, each with the same parts: read first; if you script mimlys; going back. "0.14.0, in short" becomes part of its release's section. The one long paragraph of each older section becomes a list.
- **Running mimlys as a daemon** gives each reason a task waits one row of a table, and its "Upgrading" section links to Upgrading (rule 2).

### 7. The design pages

What fixes their structure, and stays: **external design's section numbers are cited about 1 000 times from the code and the scripts, and about 280 times from the RFCs.** A number never changes and never takes new content. A section whose content moves keeps its heading and one line that says where the content is. `check-doc-refs.sh` (every REQ id defined is named in the external design, through §24), `check-req-tests.sh` (the code after `·` in a requirement's heading), `error_kinds_list.rs` (§18's heading and table) and `contract_page.rs` keep reading what they read.

- **The order of the work.** The first commit of 021b applies rule 10 (semantic line breaks) and nothing else, and shows that the rendered text is unchanged: every page's text, with its whitespace collapsed, is the same before and after. Every later commit then shows its change as changed lines.
- **External design** keeps the rules and the inner design, and links to the reference for what a user sees (about 40 800 words to about 27 000):
  - §19.1's sample becomes a link to the configuration page; its rules of validation stay, made true (a version-1 file is refused, as §19.1 also says; a backend that does not answer refuses a task's creation, as §20 says: the code decides each).
  - §19.2's table becomes a link to the command line; the `ready:` headline, the exit codes and the signals stay as rules, the paragraph on signals as a list.
  - The parts of §19.4 and §19.5 that are for a user ("What a level is, for the user", the daemon's commands as a user runs them) become links to the configuration page and the daemon's page; the socket, the hello, the one owner and the one scheduler stay.
  - §10.1 keeps how a card is rendered and kept safe; its keys are the command line's. §14.1 links to the storage page's table.
  - §22.1 to §22.5 (the release, the book, the tested blocks, the sign-off, the model jobs) move to **Landing and releasing**, merged with repository guards' rows for the same jobs; the five headings stay, each with its link. §22's opening and §22.6 (the policy) stay.
  - §23 moves to **Baseline and milestones** (a record), with requirements §26 and Appendix A; its heading stays, with its link.
  - §24 keeps one row per requirement, with two columns: the id and the sections that carry it. Its titles and milestones go: they drifted from the requirements' (H2-14).
  - Inline history goes (rule 1): the "from 0.N", handoffs, reviews, amendments and dates, about 4 000 words, in the text and in the headings. A heading keeps its REQ ids and loses its RFCs, amendments and releases; the links to the anchors that change follow (the book's link check finds each).
- **Requirements:**
  - A heading becomes `### REQ-XXX-nnn Title · T`: the milestone goes. It said when a requirement was first verified, which is history. `check-req-tests.sh`'s comment follows.
  - A body loses its history and the words of the work (87 of 247 entries) and its tags of the startup's decisions ("(D-02, C-01)", "(A-10; …)"), which name an archive a clone does not have and collide with the audit's ids (G-2). A citation of an RFC stays, as a link, where it gives the reason.
  - §0 gains an index of the features that cut across sections (the daemon, effort levels, the first hour, the contract, the release and the book), each with its ids. The sections stay as they are.
  - §26 and Appendix A move to Baseline and milestones.
- **Architecture** becomes the entry to this part (about 150 lines): the components, the daemon and the registry included; one step; the order in which the pages decide (requirements, then external design, then the registers; the reference is a reader's copy); where each thing is specified (crate → section, REQ prefix → section, guard → page); a reading order for a new maintainer.
- **The limits register:** the living status line (rule 12); each Basis says why, and links to a report where a value was measured; its history goes; "Range" as decision 10 says; a row for each limit id that the code cites and the register lacks (the reading found four, F9 and S9 to S11 in the code's comments; each one that the code still uses). The ids are not written in full here: `check-doc-refs.sh` refuses an id that is cited but not defined.
- **The threat register:** a control's cell names its controls in a sentence or two, and a threat that needs more gets a note under the table; the residual risks stay as they are; **the review log moves to Threat reviews,** as it stands: it is a record, and it grows by one row per release, of one line each, linking to the CHANGELOG or the RFC for the rest.
- **Repository guards:** an index table (the guard, when it runs, one line of what it checks, a link), then one section per job or script with the same fields (when it runs; where; what it checks; what it must not do; the requirement it holds). The hostile corpus, the Verus proof and the timing rule become sections of their own. The dated "state on" lines go: the script prints the state. The rules for landing a change move to Landing and releasing.
- **Landing and releasing** (new): how a change lands on `main` (linear, signed off, CI watched), how a release is made and published (the tag, the release workflow, the archives, the book, crates.io), and the jobs that serve them. Nothing in it is new: it is §22.1 to §22.5 and repository guards' rows, in one place.
- **The maintainers' glossary** is made true (A7 of the map of duplicates: "operator", "provider", the daemon, the milestones, `fork`), and says once that it is the exact companion of Words used in this book.
- **The contract page** is decision 12's, in handoff 021c: it keeps its tables and its reader's copy of §22.6.

### 8. The reports

- **The six reports are records, and stay records.** Each begins with one line: what was measured, when, on which release or commit; that it is not kept up to date; and where today's behaviour is written.
- **Their text is not rewritten,** with two exceptions (from RFC 020 Amendment 3): a figure or a date that is wrong, or that the same report contradicts, is corrected (I-5, I-8, I-14, I-22, I-25); a passage that a later section overrules is marked "superseded, see …" where it stands (I-13, I-16, the sweeper of I-18).
- **The index page** lists them, newest first, each with its date, release and one line of what it measured.
- **The "M2 report" was never in the repository.** It was the review of milestone M2 (2026-10), kept outside it. The register and the requirements that cite it state its two figures instead: setup under a millisecond per execution, steady state (LIM-S8), and a worker's base of 177 MiB in a release build, the compiled interpreter included (REQ-SCHED-003); measured on 0.7's development, 2026-10.

### 9. The RFCs (the architect's commit, with this RFC)

- **RFC 020 is in `done/`, retitled** "Current dependencies, and one rule for a panic", with a line saying it was "The road to 1.0" and how its "1.0.0" and "1.1" read (its Amendment 2). Its Amendment 3 is a pointer to this RFC.
- **RFC 015 is in `done/`.** It is part one, which shipped in 0.13.0. Its part two (escalation, self-review) was never scheduled, and the RFC already defers it "to the next RFC".
- **Handoff 020d became 021a,** rewritten for this RFC.
- `rfcs/README.md` and `rfcs/handoffs/README.md` follow.

### 10. The decisions on the audit's findings (RFC 020 Amendment 3, item 7, unchanged)

- **What writes to your project** (A-5, B-7). Two commands write to your project, `promote` and `rollback --promotion` (which puts back what a promotion replaced), and each asks first. A host tool writes only its task's workspace and temporary directory (Amendment 1). "The only command" goes.
- **Where the registry is** (A-6, B-16, C-13). One rule, stated in the storage page's table as a `run/` row, and linked from the other pages: `$XDG_RUNTIME_DIR/mimlys` on Linux when that variable is set; otherwise `run/` under the platform's default data directory. It is inside the data directory only when the default data directory is used.
- **The model named in the first-contact pages** (A-4). The 7B stays the one measured on whole tasks, and the commands keep its file names. The pages add that CI runs this first hour on every change with Qwen3-4B-Instruct-2507 at Q6_K (3.3 GB).
- **INV-14** (H2-17) reads: "Secrets never appear in prompts, observations or logs, nor in the environment of the worker or of a tool; an MCP server receives in its environment only the secrets its own `env_secrets` declares." This is what REQ-PRIV-003 and the code already do.
- **REQ-SCHED-001** (G-4) says what is built: at most LIM-X1 tasks run per runtime and at most LIM-X2 executions are in flight. Without a daemon, a command that would run a second task is refused `conflict`, naming the holder. Under a daemon, the task waits in line (`task.line_changed`; `queued behind task <id>`), in the state it had. Nothing is dropped. Its two sentences on a stalled task and on a decision stay. REQ-CLI-007's "reasons a task is queued" is read the same way.
- **REQ-MCP-002** (G-11) gains 0.17's rule (external design §11.1): the pins hold in every process the task runs in; a call is checked against the task's pin; `tool.unpinned` is written once per tool and task.
- **REQ-SEC-011 and REQ-ENG-004** (G-10) follow §20.1, which they cite: what is contained; the store's write rolled back as the panic unwinds; any other panic ends the process.
- **Exit codes** (D-2, F-9, H2-16). The covered codes stay 0, 1 and 2. Where a page lists them, it adds that a defect of mimlys's own ends with 101, which is not covered. §20.1 adds the one exception its hook has: an ending held up for five seconds is aborted, so the process ends by `SIGABRT` instead. The "defect of its own" section of the troubleshooting page shows the two lines as the JSON they are (B-24).
- **The limits register's "Range"** (F-14). For a row with a configuration key, it is what the key admits. For a row without one, marked "no key", it is the bound within which a later release may move the default: not a setting.
- **LIM-E4's basis** (I-8). The longest completed run of the M4 task was 11 steps on llama-server and 16 on Ollama (the M4 report's run B). 22 holds both, and the value does not change.
- **REQ-PLAT-001's reason** (G-12). 1.97 is the floor the project builds and tests (the `msrv` job). The dependencies need 1.95 (Wasmtime 48). The floor does not move.
- **The unused id between REQ-TASK-013 and REQ-TASK-015** (G-5) stays unused, and the page says so in one line after REQ-TASK-013, without writing the id in full (`check-doc-refs.sh` refuses an id that is cited but not defined).
- **REQ-ENG-008** (G-6, F-30) is met structurally, by the book's workflow and its tests under `scripts/book/`, and `scripts/req-test-map.txt` says so.
- **ROADMAP** (F-41 to F-47) and the **CHANGELOG** (F-48, C-4): decision 11.
- **Code text:** `model probe`'s help (D-5), and the comments of F-22 and H1-16. Nothing a test or a user relies on changes.

### 11. The root files

- **`ROADMAP.md` says where the project stands, in one screen.** Its parts: a status line (the latest release; no release scoped); **1.0.0: not planned** (it needs the owner's explicit confirmation, asked as its own question); **candidates, not scheduled**, each with why it waits (toml with TOML 1.1; similar 3; Wasmtime 60 within its first year, by 2027-08; adaptive effort, part two; host paths under grants, DR-016 and DR-017; LIM-X1 made configurable; `cargo` inside a Windows AppContainer, which has no remedy); **not planned** (today's "Not in v1", under that name); **how a release is made** (the gates, in four lines); **the releases so far** (one row each: version, date, what it brought, its RFC). The per-release scope tables, the milestone table and the 1.0 conditions leave it: the CHANGELOG, the RFCs and git's history hold them.
- **`CHANGELOG.md`:** its opening says what a version number means now (decision 12); each version heading gets its link definition (its GitHub release); the garble "a record of its holds a word" is mended. No released entry changes otherwise: an entry is what was said at its release.
- **`CONTRIBUTING.md`:** "reviewed by the architect" becomes "reviewed by a maintainer"; it gains "Writing the documentation" (decision 2).
- **`SECURITY.md`:** "The latest release only." ("until 1.0" goes.)
- **`README.md`:** the findings of slice A (what `init` asks, the third engine, what writes to your project), and "Read on" by the four parts.

### 12. The compatibility policy, as it holds now

The contract's page and external design §22.6 say what holds for 0.x, with no "from 1.0.0". **The promise does not change:**

- a change to a covered part that is not an addition (a removal, a rename, a meaning changed, a version raised, a version no longer read) comes only in a minor release (0.17 → 0.18), announced under "Changed";
- an addition comes in a minor release, under "Added";
- a patch (0.17.0 → 0.17.1) only fixes, and changes no covered part: the page's "Patch" bullet already says so;
- a configuration or store version stays readable for at least one minor release after the release that brings its successor, and the release that stops reading it says so in the changelog.

The contract stays frozen as 0.16.0 wrote it ("**Frozen at 0.16.0.** 0.17.0 changes no part this page covers"). "1.0.0, when it comes, follows with no change" goes.

### 13. The crates' packages

What `cargo publish` uploads is a redistribution, and crates.io is where a person who runs `cargo install mimlys` lands.

- **`crates/mimlys/README.md`** (new): what mimlys is, in three sentences; `cargo install mimlys --locked` and that `mimlys` and `mimlys-worker` are installed together; the links (the book, the releases, the repository, SECURITY). Absolute links only, since crates.io shows it apart from the repository. `crates/mimlys/Cargo.toml` names it as `readme`, and takes the workspace's `description`, `keywords` and `categories`.
- **Each of the six crates carries `LICENSE` and `NOTICE`,** the root's files, byte for byte, and a check keeps them so (in `scripts/`, run by the `rules` job).
- **The other five crates gain no README:** their description already says that they are parts of the program and not a library.
- `cargo package --list` shows the files, for each crate.

## Compatibility

- **No covered part changes.** The contract's table, the JSON table and the error-kind line keep their form, and the tests that read them keep what they require.
- **Every published address of the book stays.** Five pages are added. An anchor inside a page may change where a section is renamed; the book's link check (`scripts/book/check-links.py`) holds every link inside the book.
- **crates.io** shows the new README and the license files with the next publish, and not before.

## Phases

1. **The architect's commit:** this RFC; RFC 020 and RFC 015 to `done/`; the handoffs 021a and 021c.
2. **021a, the pages for users and the reference** (decisions 3 to 6, 10's user items, 11's README): the larger part. It goes first.
3. **021c, the root files and the packages** (decisions 11 to 13, and 10's code text), at the same time as 021a: the files do not overlap.
4. **021b, the design pages and the reports** (decisions 7 and 8, 10's design items), written when 021a is under review: its links point at the reshaped reference.
5. **Then the owner is asked** whether a 0.17.1 carries the book and the packages, with its cost.

## Not in this RFC

- **A change to what the program does.** A page that turns out to describe a defect stops the work on that point (decision 1).
- **New content beyond what a fact needs to be true and found.** No new guide, tutorial or translation.
- **The RFCs and handoffs as texts.** They are records of the work; only their folders, their index and two titles change (decision 9).
- **The released entries of the CHANGELOG.**

## Amendment 1 (2026-12-30, at the review of 021a and 021c)

021a wrote the pages from the code and found six points where the code and a text of the design, or this RFC, differ (`.git-exclude/review-requests/021a-the-pages-for-users-and-the-reference/carried-to-021b.md`). The architect read the deciding lines.

1. **Decision 10 was wrong about host tools.** It said a host tool writes only the paths a `host_write` grant names. In the code, `host_read` and `host_write` grants are reserved and refused (`config.rs:308`, `prompt.rs:186`), and a host tool writes only its task's workspace and temporary directory (external design §13.3). Decision 10 now says so; 021a's pages already did.
2. **Rollback's coverage.** The requirement and external design §7.2 say that paths LIM-W4 and LIM-W5 exclude are neither snapshotted nor restored. 021a read the snapshot's walks as taking no exclusion (`snapshot.rs:513, 640, 747, 924`); the exclusions apply when a workspace is made and when it is promoted. If 021b's reading confirms it, the requirement and §7.2 say what the code does: the snapshots cover the whole workspace, so a write there is undone. The code does more than the text promised, not less, so the text changes (handoff 021b, item 6).
3. **A wait for you does not expire.** `LIM_A1_EXPIRY_MS` is `None`; the halt reasons `approval_expired` and `question_expired` stay in the covered vocabulary, and the register says that this release gives no expiry. The pages already say so.
4. **`promote_not_allowed`** is a covered `denied` reason that this release produces nowhere. It stays in the vocabulary (a removal would change a covered part); external design §6.4 says that no stage produces it. `rejection.rs:24`'s comment loses "an effect the profile does not allow" (no stage does that).
5. **LIM-W3's range with a fixed value** is what decision 10's "Range" means for a row with no key: the bound within which a later release may move the default. No change.
6. **Two messages name the book's old place** for a local model (`readiness.rs:93`, `messages/first_hour.rs:149`): they name "Your model" (handoff 021b, item 8). The old heading keeps a line and a link meanwhile, so the messages lead to the text.

**Also decided at this review:**
- The contract page's "a fix that must change a covered part is announced in the changelog" (021c) says that such a fix comes in a minor release, as the page's own kinds say. The architect's commit after the landing.
- **Handoff 020e** (under RFC 020): a test of 0.17.0's panic rule that decides by the order of the daemon's threads (it failed once on 021c's CI) is made to decide by state. It is not part of this RFC, and it changes no page.

## Amendment 2 (2026-12-30, a partner's measurement)

A partner copied `mimlys` without `mimlys-worker`. `status` said `core`, every clause `unavailable: cannot spawn the worker: …`, and a `write_file` was approved and ran. The partner read that as a run that had lost its confinement, and suggested a line on the card, or a refusal to run, when the tier is not `full`. The architect read the code (handoff 021d gives the lines).

- **Nothing loses its confinement.** The built-in file tools run in `mimlys`, through a handle rooted at the task's copy, in either tier. The worker runs only `run_script`, `run_wasm` and host tools. Without it, host tools are not offered and the other two end as `host_fault`.
- **Two pages misled:** the glossary and Install say the worker runs "a task's actions". They say what it runs (handoff 021d, item 1).
- **The reason did not say what to do.** It repeated the system's spawn error, five times, without the missing file. It names the file and the remedy (handoff 021d, item 2). Text only; nothing covered changes.
- **No card line, no refusal.** The card describes the action, which is the same in either tier, so a tier line would suggest a risk that is not there. `core` is a supported tier, and an unreachable worker is an execution's outcome by design (external design §18).


## Amendment 3 (2026-12-31, the owner's audit of the whole documentation)

The owner asked for a careful review of this RFC's work: "we should also consider the possibility that there was an incorrect implementation. Any key requirements, design, or spec should not be wrongly lost." Then, of the whole: "take a broad, dispassionate look at the whole thing and audit and scrutinize the documentation."

Twenty-one independent reviews read the work:
- eight on the rewrite (0.17.0 → 0.17.1);
- thirteen on every page of the book, the root files, the RFCs, the handoffs, the partner letters and the program's own text, each against the code of 0.17.1 and the decisions.

The architect read the deciding code for every point that drives work.

**What it found.**
- **The book is largely true.** None of the reviews found a high finding. The validation order, effects, approvals, snapshots, promotion, sandbox clauses, events, error kinds, limits, version constants, the daemon's protocol and all 247 requirement identifiers hold against the code. The RFC 021 restructure kept every identifier and section number.
- **A few rules were lost** in the rewrite, a few meanings changed with no decision, and some facts moved to homes that say less.
- **Some sentences the code outgrew,** or never matched.
- **Some pages, mostly at the edges,** mislead a user: what a crash leaves, upgrading while a daemon runs, the Windows clean-up, the JSON shapes, and a tutorial that fails as written.
- **In some places the program does less than a decision says.** Decision 1 required the work to stop there. Three times it did not, and the architect let it pass: Amendment 1 items 2 and 4, and the review of 021b. Those points are [RFC 022](../accepted/022-the-program-held-to-its-decisions.md)'s.

**Decision 1, sharpened.** Before a page is made to follow the code, the RFC (`rfcs/done/`) and the requirement that decided the point are read. If they decided otherwise, the point is a question for the architect, not a correction of the page. A request names the RFC it read for each change of meaning.

**The points decided here:**
1. **The profile key `promote` is retired** (the owner's "A", 2026-12-31). Promotion is your command under any profile, always shown and asked. The pages say so, and that the key is accepted and has no effect. `promote_not_allowed` stays in the covered vocabulary, and no stage sends it. The program's half is RFC 022 decision 3.
2. **The ceiling is one.** REQ-CAP-003, RFC 003 decision 2 and external design §9 say "per profile"; the policy has one `[policy.ceiling]`.
   - mimlys has one principal per installation, and only you widen a task, by an explicit `grant`. So a ceiling per profile would bound you against yourself.
   - A profile is the set a task starts with, within the one ceiling.
   - The requirement and §9 say so.
3. **A tool server runs with your rights.** RFC 014 accepted that an MCP server is an unconfined program. No user page said so, and the README's promise reads as if everything the model drives is confined. The pages say so:
   - "What mimlys may do", "External tools" and the README;
   - a threat row with its residual;
   - the pointer to rypsok's own guide to narrowing its rights, which a letter to rypsok promised.

   Whether to confine a server is measured under RFC 022 decision 16.
4. **The start recovers, then checks.** External design §16.3, `architecture.md` and RFC 004 decision 6 put the integrity check first. Handoff 004c chose the other order on purpose, because the check reads the snapshot rows that the journals repair.
   - A restore verifies its backup's manifest and every object's hash before it changes anything (`mimlys/src/workspace/snapshot.rs:460-475`). So recovery before the check never writes damaged data into your project.
   - The pages say the order and why. RFC 004 decision 6 is amended by this record.
5. **Sentences the code has outgrown, amended by this record:**
   - REQ-TASK-005's "a model request in flight is cancelled": the step finishes, its action included, as `in_flight.rs` holds;
   - REQ-MDL-011's refusal under another process: under a daemon the probe runs through it;
   - REQ-TOOL-006's and RFC 009's "profile's cap": there is no such key;
   - external design §5's failure reasons `unrecoverable` and `workspace_lost`: none is produced, and a fault leaves the task `running`;
   - external design §19.5's "a client never says it does not know": `answer_lost` says it may have taken effect;
   - REQ-SCHED-007's engine-gate wait: it is bounded by the task's deadline, and LIM-M1 starts when the request is sent;
   - REQ-SBX-001's and REQ-SBX-010's "only in WebAssembly": declared host tools are the stated exception, as external design §1 has it;
   - REQ-PRIV-001 and REQ-SEC-015, written before tool servers and host tools: they name what each reads and writes.
6. **RFC 008 decision 2, amended by record.** The resolved structured-output mode is not recorded in `runtime.started`. `status` and the one-time line tell you which mode a backend uses. A new event field would change a covered part, for little worth.
7. **Two records restored as they were written:**
   - the threat reviews' 0.17 row, which the rewrite changed against the page's own rule. It lost a revisit trigger for the post-quantum residual ("rustls 0.24");
   - the release candidate's rule: never published as the latest, its draft deleted after its walk-through.
8. **Which way the contract's default runs.** External design §22 says that what the document names is covered unless the contract page marks it not covered; the contract page and §22.6 say only what the table marks is covered. The contract page's reading holds, as it is the narrower promise and the one releases have kept, and §22 says so.
9. **Every other lost, changed or misleading point** is corrected in handoff 021e, which carries each one with its lines.
10. **How a release is cut, and how the crates are published,** get a maintainers' page. Publishing to crates.io gets a threat row: what the registry holds is what a maintainer uploads, tied to the signed tag only by the procedure.
11. **The checks that would have caught these** (handoff 021f):
    - every command that prints JSON has a row in the JSON table;
    - every TOML block in the book is parsed by the loader;
    - the citations in the code resolve;
    - the contract's environment list is held both ways;
    - the requirement-to-test check fails CI (`--strict`);
    - the limits, the `detail` keys, the `denied` reasons and the macOS lists are compared with the code;
    - tests for rollback's coverage and for the worker's containment of a panic.

**Release.** 021e and 021f change no covered part. Point 8 and the two corrections of covered pages (§18's `detail` keys, the worker's Windows variables) are recorded in the changelog. They come with RFC 022's handoffs in 0.17.2, asked per release.
