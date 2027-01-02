# Contributing

Contributions are welcome. **A vulnerability is not reported or fixed in public:** read [SECURITY.md](./SECURITY.md) first.

## The terms

- mimlys is licensed under [Apache-2.0](./LICENSE), inbound and outbound: you contribute under the license you receive it under.
- Contributions are accepted under the [Developer Certificate of Origin 1.1](https://developercertificate.org/). Read it: by signing off a commit you certify what it says. There is no CLA.

Sign off every commit:

```sh
git commit -s
```

This adds the line `Signed-off-by: <your name> <your address>`, from your git `user.name` and `user.email`. Both become part of the public history; GitHub can give you a no-reply address to use instead (in your account's email settings).

The sign-off must name the commit's own author, exactly. CI refuses a pull request in which a commit lacks it, or which holds a merge commit. To add it afterwards:

```sh
git commit --amend -s --no-edit        # the last commit
git rebase --signoff origin/main       # every commit of your branch
```

`origin/main` stands for the `main` of this repository, whatever your remote for it is called.

GitHub's "Resolve conflicts" merges, and so does "Update branch" where GitHub offers it; the check refuses a merge commit, so rebase locally instead. A suggestion committed from a review has no sign-off: make the change in a commit of your own instead.

## How a change goes

1. **Open an issue first** for anything beyond a small fix.
2. **A change of design goes through an RFC:** see [rfcs/README.md](./rfcs/README.md).
3. **Open a pull request.** Every change is reviewed by a maintainer.
4. **History stays linear:** rebase on `main`; no merge commits.
5. **CI must pass.** A command block in the README or in any page of the book follows §22.3 of the external design.

## Where the rules live

- [Requirements](./docs/src/maintainers/requirements.md): what mimlys must do.
- [External design](./docs/src/maintainers/external-design.md): how it behaves.
- [Repository guards](./docs/src/maintainers/repository-guards.md): what CI checks.

## Writing the documentation

The book, the README and these files follow twelve rules. A pull request that changes them follows them too.

1. **A page describes the release it is built with.** The book is published per release (its root is the latest release's, `/dev/` is `main`'s), so a page carries no history: no "from 0.15", "since 0.16", "before 0.12", "today", "now", "no longer". What changed, and when, is in `CHANGELOG.md`; what a person upgrading must do is in the book's Upgrading page. Those two are the only homes of history.
2. **One home per fact.** What a user does and sees is in the pages for users and the reference; a rule the program must keep ("shall") is in the requirements; how it works inside, with no face a user sees, is in the external design; a number with an id is in the limits register; a threat is in the threat register. Every other place that needs the fact links to its home, in one line.
3. **A guide says what you do and what you see.** Exact edge cases are in the reference page that owns them, and the guide links there.
4. **Shapes that can be read.** A paragraph says one thing (about 120 words at most). A table cell holds a phrase or a sentence (about 40 words at most); more is a section of its own. A reference entry has the same parts in the same order as its neighbours.
5. **No words of the work.** Outside `rfcs/` and the dated reports, no page names a handoff, a review, an audit id, a milestone (M1 … M11), a run label ("run B", "S2"), an amendment's date, "the owner", "the architect" or "the lead". A requirement or a design section may cite the RFC that decided it, as a link, for its reasons.
6. **No path a clone does not have.** No tracked page names `.git-exclude/` or "the owner's archive". The RFCs and handoffs are records of the work and may.
7. **No published address breaks.** A page keeps its file, and so its URL. The table of contents (`docs/src/SUMMARY.md`) moves a page between parts without moving its file. A page that is split keeps its file for the part its links point at.
8. **A limit is given as its value.** A page for users writes "at most 22 steps", and may follow it with the id, linked to the register. A message that prints an id is quoted as printed.
9. **1.0 is not a promise.** A page states what holds for the release it describes. It does not say what 1.0 will bring, and it does not say "until 1.0", "before 1.0" or "in v1". Only `ROADMAP.md` names 1.0, to say that it is not planned.
10. **Semantic line breaks in the design pages.** In `docs/src/maintainers/` (the reports excepted), a line holds one sentence, or one clause of a long one, so that a change of a word is a change of a line. The rendered book does not change.
11. **A check keeps rules 1, 5, 6 and 9.** A script in `scripts/`, run by the `rules` job, refuses in the pages of the book (but the records; the Upgrading page may name a release, and the other words are refused there too), in `README.md`, `CONTRIBUTING.md` and `SECURITY.md`: a release aside, a handoff, an amendment, "the owner", "the architect", "the lead", `.git-exclude`, `in v1`, `until 1.0`, `Baseline 1.0`. A line it must accept (a command that prints such words, quoted) is named in an allow-list with its reason.
12. **The status line of a living page** (the requirements, the external design, the registers, the glossary, the architecture, repository guards) reads: "**Status:** a living document: it describes the latest release; what changed when is in the CHANGELOG. First baseline 2026-10-02."

