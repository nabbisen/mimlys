# Handoff 021a: the pages for users and the reference

**Status:** done (#352, `9c9aa9a`, 2026-12-30). 0.17.1 is released with it. Opened 2026-12-30. [RFC 021](../../done/021-the-documentation.md), decisions 1 to 6 and 10, and decision 11's `README.md`. It was handoff 020d (RFC 020 Amendment 3), never begun; the restructure is new. **Documentation only:** what the program does does not change.
**Input.**
- The dev team's audit, `.git-exclude/review-requests/documentation-audit/` (its README and `findings/A.md` … `findings/E.md`). The ids `A-7`, `D-22` are that audit's.
- The map of facts with more than one home, `.git-exclude/reviewed/documentation-restructure/duplicates.md`. Its ids are `dup A1` … `dup A11` (contradictions between pages) and `dup B1` … `dup B38` (duplicates).
**Base.** `main` at the commit that carries this handoff.
**Runs beside 021c**, whose files do not overlap with these. 021b (the design pages) is written while this one is reviewed.

## The rule

**The code at 0.17.0 is the truth.** Where a page and the code differ, the page changes. If the code looks wrong instead, stop on that point, say so in the request, and leave the code. Read the deciding code yourself before changing a sentence: the audit's "probable" and "unsure" and the map's contradictions are questions until you have read it.

**Move, never lose** (RFC 021 decision 1). A fact you take out of a page must be in its one home when you are done. The request lists every move.

## The pages

Pages for users: `introduction`, `getting-started`, `install`, `what-mimlys-may-do`, `how-a-task-runs`, `several-tasks`, `running-as-a-daemon`, `reference/storage`, `when-something-goes-wrong`, `upgrading`, `uninstalling`, `glossary`, and the new `model.md`.
The reference: `reference/cli`, `reference/configuration`, `reference/decisions-and-tools`, `reference/external-tools`, `reference/host-tools`.
Also `SUMMARY.md` and `README.md`.

**Not here:** `maintainers/*` (021b; the contract page's wording is 021c's), `CONTRIBUTING.md`, `SECURITY.md`, `ROADMAP.md`, `CHANGELOG.md` and code (021c). A link from one of your pages into `maintainers/` stays; if its anchor is wrong, fix the link.

## Items

1. **The parts of the book** (decision 3). `SUMMARY.md` in four parts: Using mimlys, Reference, Design, Reports, with the pages decision 3 lists. For the pages 021b will make (Threat reviews, Landing and releasing, Baseline and milestones, the reports' index), add nothing yet: 021b adds them. Move "The contract" to Reference (its file stays). The introduction names the four parts; README's "Read on" follows them. **No file moves** (rule 7).
2. **Your model** (decision 5). Make `docs/src/model.md` from configuration's "A local model", "The decision transport" and "Is this model appropriate?", with decision 10's sentence on CI's model (Qwen3-4B-Instruct-2507 at Q6_K, 3.3 GB). The spike and report labels (S2, run B, M4 §6) become what was measured, with a link to the report where one exists. "Proxies" (configuration :505) is about `interpreters install`: it goes to "Interpreters". Getting started's step 5 and the command line's `model probe` link to the new page; configuration keeps one line and a link for each section that left.
3. **The command line** (decision 4). The order: what a command does with the store; the global options; the exit codes (0, 1, 2 covered; 101, not covered, for a defect of mimlys's own); `<task>` and durations; **one index table** (command and synopsis, one line, the example's link); **one section per command or group** with the same parts in the same order (synopsis; what it does; options as a list; what it prints, linking its row of "JSON output"; its refusals with their kinds); the approval prompt; the plan prompt; when the reader of the output goes; signals ("When an outcome is unknown" becomes a section of its own, dup C); JSON output; words a newer release wrote.
   - **Keep, in form:** the "JSON output" table and its "any error" line (`contract_page.rs`, `error_kinds_list.rs`).
   - **`book_guard.rs` reads the index table** (each leaf command, a row, a link to a page that runs it). If the new table needs its parser to change, change what it parses, not what it requires, and show a mutation (a row removed) that still fails.
   - The `daemon …` rows restate the daemon page (dup B10): the section keeps flags, output and refusals, and links to the daemon page for behaviour.
4. **Configuration** (decision 5): the annotated sample stays at the top; a table per section of the file (key, type, default, meaning, range or its limit's link); the guides that stay are short. Its two "Logs" texts become one (dup B35, and dup A9 settled by the code). "Where a backend is" loses what is not about it (dup C: "A task keeps the profile it was made under", "A redirect is never followed" become sections of their own).
5. **The guides** (decision 6). Each page by rules 1, 3 and 4.
   - Every history aside out, by the map's table D (about 140 in these pages): what a person upgrading needs goes to `upgrading.md`'s section of that release, if it is not there already.
   - Edge cases to their home: for example How a task runs' "What a tool printed" (dup B21) to `task output` in the command line, leaving two sentences and a link; "What is bounded today" (dup B16, C) becomes "What is bounded", one line per bound with its value and a link to the register.
   - Upgrading: one section per release, newest first, each "Read first; If you script mimlys; Going back", lists instead of long paragraphs; "0.14.0, in short" joins its release (A-13); "the release that prepares 1.0.0" goes (rule 9).
   - Running mimlys as a daemon: each reason a task waits, one table row; its "Upgrading" links to Upgrading (dup B11).
   - Several tasks: "What to look at" (dup C) is renamed for what it holds, or its content goes to its homes.
   - Host tools' "Removing mimlys" becomes a link to Uninstalling (dup B32; E-27).
   - Storage's per-release matrix of going back (dup B3) is Upgrading's; storage keeps a paragraph and a link.
6. **One home per fact** (rule 2): apply the map's B rows whose home is one of your pages (B1, B3 to B14, B16 to B23, B26 to B35, B37, B38's command-line side). A row whose home is the external design is 021b's: here, make your page's copy true and short, and leave the design page alone.
7. **The findings** of `findings/A.md` to `E.md` and the map's contradictions dup A3 to A6, A8 to A10, each settled by the code. RFC 021 decision 10 decides what writes to your project, where the registry is (a `run/` row in storage's table, linked from the others), the model named, the exit codes and the JSON lines of "mimlys ended after a defect of its own" (B-24). Also:
   - **C-6:** the `daemon restart` blocks take `--config "$config"`, as every other block of the page does.
   - **D-22:** the configuration page says that an unresolvable secret reference stops the whole configuration, for every command; its example of `backend_unusable` becomes a script that cannot be read (`config.rs:1296`; `backends.rs:380-390`).
   - **C-22:** the page is right (`mimlys-exec/src/confine/windows.rs:1268-1300`): no change.
   - **E-18:** take the revision from the output of CI's rypsok job (the `status` line). If no run shows it, write `<negotiated>`, and say that it is the one both sides agree on.
   - **C-10:** the known limit stays, said as a known limit with no release in it, unless a test shows it fixed.
   - **Limit ids** (rule 8): a value in words; the id may follow, linked. A message that prints an id is quoted as printed.
   - The **user glossary** names the nine states (dup B4: `recovering` included, with a few words) and links to the maintainers' glossary as its exact companion.

## Checks

- `sh scripts/check-doc-refs.sh`, `sh scripts/check-rfcs.sh`, `sh scripts/check-book-blocks.sh` and `sh scripts/check-req-tests.sh` pass; `cargo test -p mimlys --test book_guard --test contract_page --test error_kinds_list --test book_blocks` passes (by the thermal rule).
- The book builds (`mdbook build docs`), and your link and anchor script finds nothing broken; CI's book jobs run the link check on the built book.
- CI runs the tested blocks of every page on three platforms: a block you change must still pass there. A block you move keeps its marks.
- **Rule 11's words:** `grep -n -E '\b(from|since|before|until|as of) 0\.[0-9]+|[Hh]andoff|Amendment [0-9]|the owner|the architect|\.git-exclude|owner.s archive|in v1|until 1\.0|Baseline 1\.0'` over your pages (but `upgrading.md`) prints nothing, or only lines you list with a reason. 021b turns this into a script.
- **Size:** report each page's words and its longest line, before and after.

## Pull request

**One pull request, one commit per page** (`SUMMARY.md`, the introduction and README together), so that each page is reviewed on its own, and the new page in the commit of the page it leaves. Sign off every commit (DCO).

## What to return

`.git-exclude/review-requests/021a-the-pages-for-users-and-the-reference/README.md`, with:
- **every finding** of `findings/A.md` to `E.md` and every map row of yours: done (the commit), settled with no change (why, with the code's path and line), or not yours (whose);
- **every move:** from where, to where;
- every point where the code looked wrong instead of the page;
- the checks' output, and the sizes before and after;
- anything you found that neither the audit nor the map did.
