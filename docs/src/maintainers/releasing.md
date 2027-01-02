# Landing and releasing

**Status:** a living document: it describes the latest release; what changed when is in the CHANGELOG.
**Informative**, except where it cites a requirement.
How a change lands on `main`, how a release is made and published, and the jobs that serve them: the release workflow, the book's workflow, the tested blocks, the sign-off and the model jobs.
The other checks are in [Repository guards](./repository-guards.md).
[External design §22](./external-design.md) keeps the numbers of these five and points here.

## Landing a change

- **A change is reviewed as a pull request.**
  Every commit carries the author's sign-off (see [The sign-off](#the-sign-off)), none is a merge commit, and the history of `main` stays linear: a branch is rebased, never merged.
  A change of design goes through an RFC first.
  A maintainer reviews every change.
  A maintainer lands a series of commits by fast-forward, after `scripts/check-dco.sh` accepts them: the `dco` job runs on pull requests only, so a series landed without a pull request of its own is checked by the script.
- **No job is a required status check on `main`.**
  A maintainer lands commits by fast-forward, often as a series rebuilt to be linear that has no run of its own, and a required check would block those pushes.
  If merging ever moves to pull requests, every job becomes a required check together, as one decision.
  The jobs are watched instead, at no extra cost:
  - **before landing,** a maintainer checks the result of every job on the run being landed, `verus` included;
    a red job stops the landing;
  - **after every push to `main`,** a maintainer checks `main`'s run, `verus` included;
    a red job is fixed or reverted before the next landing;
  - **at each release,** the candidate's `verus` result and the age of the Verus pin are part of [the readiness check](#the-readiness-check).
- **Upgrades of Verus and its toolchain are deliberate:** at most one per release, as their own change, never to fix a red job.
- **A developer needs nothing more.**
  Only a change to `crates/mimlys-exec/src/confine/dacl_wait.rs` or to `verify/` asks for `sh verify/run.sh` locally, and CI runs it either way.
- **The rules of the workflows:**
  - tools are pinned to a version (`mdbook`, `cargo-deny`, Verus, the rypsok the book names), never `latest`;
  - the Rust compiler is not pinned: it is `stable` as it is when the job runs, except in the `msrv` and `verus` jobs, so a new lint under `-D warnings` can turn `main` red with no change of its own;
  - actions are pinned by commit hash, with the release in a comment;
  - a new job never changes what an existing job runs;
  - a job has `contents: read` unless it says otherwise, and only the jobs named below have more;
  - a value that comes from outside (a tag name, a ref) reaches a script through `env`, never through `${{ }}` in the script's text.

## The release

**One workflow, `.github/workflows/release.yml`,** turns a maintainer's signed tag into archives and a draft release.
The signed tag is the human approval: everything after it is automated, and nothing in the workflow holds the maintainer's key.

- **Runs:**
  - on a pushed tag `X.Y.Z` or `X.Y.Z-<pre>`, with no `v`: every job, and a draft release;
  - on every pull request that changes `.github/workflows/release.yml`, `.github/release-signing-key.asc`, `scripts/verify-release-tag.sh` or `scripts/test-verify-release-tag.sh`: every job but the publication, so that a tag is never the workflow's first run.
    The archives and `SHA256SUMS` are kept as the run's artifacts for three days, and nothing more runs.
- **A pre-release tag** (`0.15.0-rc.1`, for example) is checked as any other: its name is the workspace version at its commit on `main`, so that commit says `version = "0.15.0-rc.1"`.
  Its draft is marked pre-release, is never published as the latest, and is deleted when its walk-through is done.
  Its archives are what a walk-through before the release installs.
  A maintainer decides per release whether to sign one.
- **Holds:** REQ-ENG-007.
  A change to the workflow, the key file or the scripts is exercised in full, up to the attestation, before any tag.

### The tag is checked

The job `tag` runs `scripts/verify-release-tag.sh <tag>` before any build.
The script needs Bash, git and gpg, prints `accepted: …` and exits 0, or prints `refused: …` with the reason and exits 1.
It refuses:

- a tag whose name is not `X.Y.Z` or `X.Y.Z-<pre>`;
- a tag that is not annotated, or whose name inside is not the name of the ref (a signed tag moved to another name);
- a signature that is missing, bad (`BADSIG`, expired or revoked key), or not by the pinned key.
  **The pin is two things that must agree:** the public key in `.github/release-signing-key.asc`, imported into an empty keyring of the run's own, and the fingerprint `25757DA6CBF7022C4E14CCAC1B3066B87DB99A34`, written in the workflow as `RELEASE_KEY_FINGERPRINT`.
  What decides is the primary-key fingerprint of the `VALIDSIG` line of `git verify-tag --raw`.
  The human-readable output is never read: anyone can make a key with a maintainer's name in its user id;
- a tag whose name is not the workspace version in `Cargo.toml` at the tag's commit;
- a tag whose commit is not on `origin/main`.

A bad signature is refused by two layers: `BADSIG`, which names the reason, and the count of `VALIDSIG` lines, which any signature that does not hold fails to reach (`the signature cannot be verified with the pinned key`).

On a pull request there is no tag to push, so the job checks the test instead:

- `scripts/test-verify-release-tag.sh` shows the latest release tag accepted, and refuses an unsigned tag, a lightweight tag, and a tag signed by a key made in the job (with a maintainer's name in its user id), with and without the key file swapped;
- with a made key standing for the pinned one, in a tree of its own, it shows a signed tag of the workspace version on `main` accepted, and refuses a tag of another name, a signed tag moved to another name, a signed tag whose message was altered after signing (a new tag object made by `git mktag` from the signed one's text with a line added: the signature is bad), and a signed tag off `main`;
- `--mutants` removes each check in turn, and reads the human-readable output in place of `VALIDSIG`, and every verdict set must fail; the `badsig` mutant shows the second layer still refusing the altered tag;
- a last step shows that a tag fetched by name into an empty clone stays annotated (a lightweight tag's object type is `commit`).

### The builds

One job `build` per target (shown as `archive (<target>)`) runs `cargo build --release --locked -p mimlys --bin mimlys --bin mimlys-worker --target <target>`, with no cache: a release is built from a clean checkout of the tag's commit.

- **The compiler is exact.**
  `RELEASE_RUSTC` in the workflow's `env` names one `rustc` release, written as three numbers (the toolchain action reads `1.100` as the Nth release of its own count).
  Its value is the `rustc` of the green `ci.yml` run of the release candidate, so the release is built by the compiler that tested it.
  The toolchain action `ci.yml` pins installs exactly it, and the build step prints `rustc -vV` and fails before building if the installed release is another.
- **Windows links the C runtime statically** (`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS=-C target-feature=+crt-static`, read for that triple alone, and not in `.cargo/config.toml`), so no Visual C++ Redistributable is needed.
- **Both macOS builds target macOS 11 and later** (`MACOSX_DEPLOYMENT_TARGET=11.0`).

| Target | Runner | Note |
|---|---|---|
| `x86_64-unknown-linux-gnu` | `ubuntu-22.04`, the oldest Ubuntu runner GitHub offers | glibc floor 2.34, the floor the Install page states; the binaries' highest `GLIBC_` symbol may not pass it; the runner's own 2.35 is not the limit |
| `aarch64-unknown-linux-gnu` | `ubuntu-22.04-arm` | the same floor |
| `x86_64-pc-windows-msvc` | `windows-latest` | |
| `aarch64-apple-darwin` | `macos-latest` | |
| `x86_64-apple-darwin` | `macos-latest`, run under Rosetta 2 | tested under Rosetta 2 only |

Each archive is `mimlys-<version>-<target>.tar.gz` (`.zip` for Windows), holding one folder of the same name with `mimlys`, `mimlys-worker`, `LICENSE`, `NOTICE` and `README.md`.
The smoke test requires exactly those files.

### What the binaries ask of the machine

A step unpacks each archive as a user would and reads its two binaries, so that the page cannot be wrong while the release is built.
It prints what each asks of the machine, and fails on a floor passed:

- **Linux:** no `GLIBC_` symbol above 2.34, the floor the Install page states; the highest is printed.
  A build that asks for more fails, and the page and this floor change together or not at all.
  A binary in which no `GLIBC_` symbol is found fails too: a file that was not read is not a pass;
- **Windows:** no `vcruntime*` or `msvcp*` DLL among the DLL names in either `.exe`, **and `kernel32.dll` among them.**
  Every Windows program names it, so a file in which it is not found was not read, and fails;
- **macOS:** a minimum of 11.0 in `LC_BUILD_VERSION` or `LC_VERSION_MIN_MACOSX` (`otool -l`).

**The step fails closed:** a runner system it does not know fails, as does a floor it cannot read.

### The smoke test

The smoke test runs on the runner that built the archive, from the unpacked archive, in a temporary data directory and never the runner's own.

- `mimlys --version` prints `mimlys <version>`, the tag's version.
- `mimlys --config <temporary> --json demo --yes` says `outcome: "completed"` and `promoted: true`: the binary, the worker, the store, the workspace and the card, with no model.
  The configuration names a temporary `data_dir`.
  On Linux and macOS the variables that name the user's folders (`HOME`, `XDG_*`) are moved to temporary ones too, because the registry of running runtimes lives in the user's runtime or data folder.
- **The runner's own folders are compared before and after.**
  On Linux and macOS nothing named for mimlys may appear.
  On Windows only what the system and the registry make for any runtime may appear: `mimlys\run\registry.lock`, and the worker's AppContainer profile (`%LOCALAPPDATA%\Packages\mimlys-<hash>`), which the system makes.
  Never a store or a project.
  [Storage](../reference/storage.md#the-registry) says where the registry is.

### The publication

The job `sums` runs on every pull request and every tag, read-only:

- **`SHA256SUMS`:** one line per archive, `<sha256>  <file name>`, sorted by name, five lines;
  written, and checked back with `sha256sum -c`;
- the attestation's two patterns (`ls -1 dist/*.tar.gz dist/*.zip`) must list the five archives and nothing else, so that a pull request shows what the attestation will name.

The job `publish` runs **on a tag only**, after every build and smoke test passed.
It checks nothing out and builds nothing:

- it checks again that the files are the ones that were summed;
- **one attestation names every archive by its digest** (`actions/attest-build-provenance` on `dist/*.tar.gz` and `dist/*.zip`), binding each to this repository, this workflow and the tag's commit;
  `gh attestation verify <archive>` checks one archive against it;
- **a draft GitHub release** titled `<version>` on the tag, with the archives and `SHA256SUMS`, created with `--draft --verify-tag`.

**A maintainer publishes the draft** with its notes (`gh release edit <version> --draft=false --latest --notes-file …`) after checking it ([How a release is cut](#the-draft-is-checked-before-it-is-published) says how).
A release with a `-` in its tag is a pre-release, and is not published as the latest.
The workflow never publishes a release, a crate or the book.

### Permissions

- The workflow's default is `contents: read`, and no job uses a cache.
- Only the publication job has `contents: write`, `id-token: write` and `attestations: write`.
- The workflow's token (`GITHUB_TOKEN`) and the OIDC token of the publication job are the only credentials anywhere in it, and no secret is held.
- Every action is pinned by commit hash, as in `ci.yml`.

### What a user checks

[Install](../install.md#download-and-check) shows each step:

- the archive against its line of `SHA256SUMS` (`sha256sum -c`, or `Get-FileHash` on Windows);
- `gh attestation verify <archive> --repo nabbisen/mimlys`.

macOS and Windows show their warning for an unsigned program; the page says what each shows, and asks for the attestation first.

**Never:** an update by itself, an installer script, a `curl | sh`.
`cargo install --locked mimlys` stays.

## The book

**One site, `https://nabbisen.github.io/mimlys/`, built by `.github/workflows/book.yml`.**
REQ-ENG-008 is met structurally by this workflow and its checks (`scripts/req-test-map.txt`).

- **What is where:**
  - **the root** is the book of the latest release, the one GitHub marks latest (`releases/latest`).
    A pushed tag, or a draft release, does not move it; publishing the release does;
  - **`/dev/`** is the book of `main`.
- **Runs:**
  - on every push to `main`;
  - on demand (`workflow_dispatch`, from `main`);
  - on `release: published`, by dispatch.
    That event runs on the tag's ref, and the `github-pages` environment deploys from `main` only (its one branch policy).
    So on that event the job `on-release`, the one job with `actions: write` and nothing else (no checkout; the repository is named by `GH_REPO`), runs `gh workflow run book.yml --ref main`.
    The run it starts is an ordinary on-demand run of `main`, and the build and deploy jobs do not run on the event itself (`if: github.event_name != 'release'`);
  - on a pull request that changes `.github/workflows/book.yml`, `scripts/book/`, `scripts/verify-release-tag.sh`, `.github/release-signing-key.asc` or `docs/`: a dry run, in which both books are built, decorated and checked, and the site is kept as the artifact `book-dry-run` for three days.
    Nothing is uploaded as a Pages artifact or deployed.
- **Concurrency:** the group `pages` for a push and an on-demand run, never cancelled while it runs; a dry run has a group of its own, and so has the release event's short job.

### The build

One read-only job `build`, in this order:

1. **The pin is `release.yml`'s:** the two `RELEASE_KEY_FINGERPRINT` values are compared, and the run fails if they differ.
2. **The root's tag is checked.**
   The latest release's tag (`releases/latest`) is fetched by name and checked by `scripts/verify-release-tag.sh`, from `main`'s tree, before any book is built.
   A refused tag fails the run, and the site stays as it was.
3. **mdbook 0.5.4** is installed from crates.io with `cargo install --locked` in every run, and **never restored from a cache:** what is deployed is built by a tool installed in the same run.
   That checks the crate's checksum against the index; a release binary is never downloaded.
   The version is tied to the reader's options by a test (`book::MDBOOK_CHECKED`): to move mdbook, check the options again (the comment in `crates/mimlys/tests/book/mod.rs` says how), then move the workflows and the constant together.
   (The `rules` job of `ci.yml` publishes nothing, and keeps its cache.)
4. **The two books are built,** each with its own `site-url` (`/mimlys/` for the root, the tag's tree; `/mimlys/dev/` for `/dev/`, `main`'s tree), so that its 404 page and its search work.
5. **`scripts/book/check-links.py`** reads `/dev/`'s book as mdbook built it, before the decoration, in every build and every dry run, and fails, naming each page, on a link or an anchor that does not resolve inside the book: a file that is not there, an `id` that the target page does not have, a link that leaves the book.
   Links to other sites are counted and not followed.
   The root, an older release's book, is not checked, since it cannot be changed.
   `scripts/book/test-links.sh` shows each refusal on a small book of its own.
6. **`scripts/book/decorate.py`** decorates both books.
   It comes from `main`'s tree, never from the tree being built (on a dry run, from the pull request's own tree), so that an older release's book gets the decoration too.
   It is static HTML and needs no JavaScript:
   - **every page names its version:** `mimlys <version>` at the root, and on `/dev/` "development version: `main` at `<short commit>`, `<date>`";
   - **every `/dev/` page carries a banner:** "This describes the development version of mimlys, not a release.
     For mimlys `<version>`, read the book of the latest release."
     It links to the same page at the root when that page exists, and to the root's first page otherwise;
   - **every root page links to `/dev/`** once, in the version line.
7. **`scripts/book/check-decorated.py`** reads the assembled site again, independently, and fails naming each page that has no version line, a `/dev/` page without its banner, a banner on a root page, or a link that does not resolve to a file of the site.
   `scripts/book/test-decorate.sh` makes two small books and shows the fallbacks, the nested pages, the 404 page (which sets a `<base href>`) and each refusal of the check.

### The deploy

The job `deploy` is the only one with `pages: write` and `id-token: write` (environment `github-pages`, `actions/deploy-pages`).
It runs on a push or an on-demand run of `refs/heads/main`, and on nothing else: never a pull request, another branch or the release event itself.
The build job has `contents: read` and uploads with `actions/upload-pages-artifact`.
Every action is pinned by hash.

## How a release is cut

This is the order of a release, from its commit to the crates.
The workflow that turns the tag into a draft is [The release](#the-release); the book's is [The book](#the-book).
A maintainer does each step by hand, and the steps before the tag are reviewed as any change is.

### The release commit

One commit, which goes as a pull request and changes only what a release changes:

- **The version:** `[workspace.package] version` in `Cargo.toml` and the five `=` pins between the crates (`mimlys-core`, `mimlys-persist`, `mimlys-exec`, `mimlys-model` and `mimlys-mcp`); `Cargo.lock` follows.
- **The CHANGELOG:** the release's date and its lead.
- **The pages that name the release:** its section of the Upgrading page, the version in the blocks of the Install page, and the roadmap's status line and table of releases.
- **The records' as-of lines:** the contract page's line that says which releases change no covered part, and the "Record" line of [Baseline and milestones](./milestones.md) (with its list of releases that carry no milestone) and of [Threat reviews](./threat-reviews.md).
- **The threat reviews' row:** one row of one line, which links to the CHANGELOG or the RFC for the rest.
- **The RFCs:** each one the release completes moves from `rfcs/accepted/` to `rfcs/done/`, with its status line and the index of `rfcs/README.md`.
- **`RELEASE_RUSTC`** in `.github/workflows/release.yml`, and the comment above it, which names the green `ci.yml` run of the candidate's pull request and the `rustc -vV` line of that run ([The builds](#the-builds)).

The commit changes `.github/workflows/release.yml`, so its pull request runs the release workflow's dry run: every job but the publication, with the archives kept for three days ([The release](#the-release)).

### The readiness check

The readiness check is what a maintainer reads before the tag is signed:

- `main`'s CI is green on the release commit, on every platform and in every job;
- the skip baselines are unchanged: the counts of skipped tests that the `check` job prints for each platform (`skipped tests on <os>`, `not served on <os>`, `other skips of the served run on <os>`);
- the `verus` job's result, and the age of the Verus pin ([Landing a change](#landing-a-change));
- the `deny` job: `cargo deny` finds no advisory, license, ban or source that fails;
- the walk of the candidate, when there is one.

### A release candidate

A maintainer decides per release whether to sign a candidate, a tag `X.Y.Z-rc.N` on a commit whose workspace version is that name.
It goes through the same steps, up to the draft, which is checked as any draft is.
Its rule is [The release](#the-release)'s: its draft is marked pre-release, is never published as the latest, and is deleted when the walk-through is done.
A candidate that is published at all is published with `gh release edit <version> --draft=false --prerelease`, and never with `--latest`.

### The signed tag

- `git tag -s X.Y.Z` on the release commit, once it is on `main`: the name is the workspace version, with no `v`.
- The key is the one that `.github/release-signing-key.asc` holds, and `git tag -v X.Y.Z` shows the signature before anything is pushed.
- Then the tag is pushed: the push starts the release workflow, whose first job refuses a tag that is not signed by that key ([The tag is checked](#the-tag-is-checked)).
- **To change the key,** change the key file and `RELEASE_KEY_FINGERPRINT` in `release.yml` and in `book.yml`, in one reviewed change.
  The pull request runs the dry run and the test of the tag check, and the book's build compares the two fingerprints.

### The draft is checked before it is published

The workflow leaves a draft with the five archives and `SHA256SUMS`.
A maintainer checks it before publishing:

- each archive against its line of `SHA256SUMS` (`sha256sum -c`);
- each archive with `gh attestation verify <archive> --repo nabbisen/mimlys --signer-workflow nabbisen/mimlys/.github/workflows/release.yml --source-ref refs/tags/<version>`, which names the workflow and the tag that must have made it;
- the notes.

Then `gh release edit <version> --draft=false --latest --notes-file …`.
A pre-release is published with `--prerelease` and not `--latest`, as above.

### The crates

- `cargo publish --workspace --locked`, from a clean checkout of the tag; cargo orders the six crates.
- The registry's versions are checked: all six crates are at the release's version.
- A clean `cargo install mimlys --version X.Y.Z --locked` builds and runs.

The registry token is the maintainer's, and is never in CI: the release workflow holds no secret and never publishes a crate.
[The `package` job](./repository-guards.md#the-package-job) runs the dry run, `cargo publish --workspace --dry-run`, on every change.
What the registry holds is what a maintainer uploads, and nothing ties it to the signed tag but this procedure (THR-42).

### The book, after the release

The book's workflow is run by hand after the release is published (`workflow_dispatch`, from `main`).
Publishing the release starts a run of its own ([The book](#the-book)).
A maintainer then checks the root: it is the book of the new release, and every page names its version.

### The monthly rebuild of the interpreter

The `interpreters` workflow rebuilds the pinned interpreter every month and on demand, and compares the hash with `tools/interpreters/quickjs/expected.sha256` ([The pinned interpreter](./repository-guards.md#the-pinned-interpreter)).
A red run is a review item and not a release blocker: the pin is what the binary verifies, and a pin moves only through a reviewed change (REQ-ARCH-007).
A maintainer reads the run, which prints the two hashes, and brings a mismatch to review.

## The tested blocks

**Holds:** REQ-ENG-009.
Every command block a newcomer may copy is run in CI on the platforms it is written for, or says why it is not; every command of the command line is shown working.

### The pages

The pages are `README.md`, `docs/src/introduction.md` and **every page that `docs/src/SUMMARY.md` links**, in the four parts of the book: Using mimlys, Reference, Design and Reports.
The check reads the structure it needs from `SUMMARY.md` and refuses a book whose structure it cannot read: `README.md`, the introduction or `SUMMARY.md` missing; a line under a part that is not one link; a link that is not the path of a `.md` page; a linked page that is not a file; a `SUMMARY.md` that links no page.

### The marks

In those pages a command block is a fenced block whose language is `sh` or `powershell`.
There is one way to mark a block, and one runner.
The info string carries exactly one mark:

- **`tested`** (`sh,tested`, `powershell,tested`): CI runs it;
- **`tested=model`:** the model job runs it (see [The model jobs](#the-model-jobs)), in a world where an engine serves the job's small model at the engine's usual address; it counts as `tested` for the guard below;
- **`untested=<reason>`**, the reason one of:
  - `install`: it downloads or installs mimlys itself, or downloads a part of it (the JavaScript interpreter);
  - `model`: it starts a model engine, or needs one or a model that the model job does not provide as written (a 7B-class model named by its file, a second backend, a network the job has not);
    a block the model job can run as written is `tested=model`, not `untested=model`;
  - `machine`: it changes the person's system beyond mimlys's own folders (uninstalling, a grant on a user folder);
  - `illustration`: it shows a shape to adapt, such as a placeholder path, and is not meant to be run as written.

The retired `<!-- tested -->` marker is refused: the one mark is `tested` in the info string.

### The languages

The languages are a list of what is allowed, not of what is refused.
In every page a fenced block's language is one of:

- **command languages:** `sh` and `powershell`;
- **output and configuration languages:** `text`, `toml`, `json` and `diff`.

A command is `sh`, and what it prints is `text` (`console` is not on the list).
Anything else is refused, naming the line and the language, and so is a block with no language.
The spelling is exact: `Bash`, `SH` or `PowerShell` is refused with the spelling to use.
A new output language is added to the list on purpose, in the check and its fixtures together: the lists are `COMMAND_LANGUAGES` and `OUTPUT_LANGUAGES` in `crates/mimlys/tests/book/mod.rs`, and each allowed language has a passing fixture `allowed-<language>.md`.

### Which shell, at a glance

Neither GitHub nor the book shows a block's language.
So a reader sees two identical blocks as the same command written twice, and cannot tell which of two different blocks is theirs.
A command block is therefore exactly one of these:

- **One block for both shells,** when the command is the same in both: a `sh` block marked `both-shells`, written last (`sh,tested,both-shells`), with no twin and no label.
  The runner runs it with `sh` on Linux and macOS and with `powershell` on Windows.
  This one block, run in both, meets the rule that a command a user types has a PowerShell form.
- **Twins,** when the command differs: a `sh` block followed by its `powershell` twin, each under its label.
  The label is a paragraph of its own, the last one before the block: exactly `On Linux and macOS:` before the `sh` twin, and exactly `On Windows:` before the `powershell` one.
  It follows an empty line, is indented as the fence, and has only empty lines between it and the block.
- **A block for one platform:** `unix-only` on a `sh` block, under `On Linux and macOS:`; `windows-only` on a `powershell` block, under `On Windows:`.

`unix-only`, `windows-only` and `both-shells` exclude one another, are written last (a platform word is the last word of the info string), and `both-shells` is written on a `sh` block only, so that a command has one spelling.
Output and configuration blocks (`text`, `toml`, `json`, `diff`) are not command blocks and carry no label.
A `toml` block is one of three, and the test `book_toml.rs` holds it: a whole file that the configuration loader reads (no mark), a part of a file (`toml,fragment`, with no `config_version`), or a file of another program, such as rypsok's (`toml,other`, which the loader does not read).
A secret named `env:NAME` in a whole file is given a fixed value in that test, so that a sample loads where the variable is not set.

### A command is shown once

- A `unix-only` block next to a `windows-only` one of the same text is one command, written once, `both-shells`.
- Twins whose text is the same are refused: byte for byte inside the fences, the fence's own indentation aside, and blanks at the end of a line and empty lines at either end make no difference.
  The refusal says to write the command once, `both-shells`.
- A label stands over its own block only: a label over an output block, over another label or over nothing is refused.
  A near-label over a command block is refused, naming the exact label: a label in another case, without its colon, or in emphasis.
- A `both-shells` block under a label is refused (also as the last line of a paragraph, list item or quote, or past a comment or a link definition), and so is `both-shells` on a `powershell` block or beside `unix-only` or `windows-only`.
- **A command block holds printable ASCII, tabs and line ends only.**
  A character a reader cannot see or tell from a space (a no-break space, a zero-width one, a direction mark) would make two twins look the same, or a copied command fail.
  The refusal names the line and the code point (`U+00A0`), a byte that is no part of a UTF-8 character as a byte, and gives one refusal for a line, for its first.
  One that is needed is admitted on purpose, in the check and its fixtures together.

### Which renderer judges

`README.md` is read as GitHub renders it, and the book's pages as mdbook renders them; a page of the book can be read on GitHub too.
So the rules hold under both, on every page.
Where the two differ, the stricter reading wins: an unclosed `<!--` hides what follows on GitHub, though mdbook closes it.

### The check

**The job `book-blocks`** (Linux, on every push to `main` and every pull request) runs `scripts/check-book-blocks.sh`, a thin entry to the Rust check `crates/mimlys/tests/book_check.rs`.
It reads the pages with a Markdown parser (`pulldown-cmark`, the parser mdbook renders with; a dev-dependency of the `mimlys` crate and of nothing that ships), and the runner and the guard read them with the same code (`crates/mimlys/tests/book/`), so the three cannot disagree on what a block is.
It fails, naming the file and the line, on:

- a command block with no mark, or two marks; a word in the info string that is none of those; a reason outside the set;
- a missing twin: a `sh` block with no `powershell` twin after it, or a `powershell` block with no `sh` twin before it, unless `unix-only`, `windows-only` or `both-shells`;
- twins of the same text, and a missing or wrong label, as above;
- a block whose language is not on the list, or that has none;
- a book structure it cannot read, as above;
- **what it might read differently from the renderers.**
  A block it might misread is refused, never passed:
  - raw HTML, any tag, inline or as a block (`<pre>`, `<script>`, `<style>`, `<textarea>`, an anchor, a line break), except a comment that stands on lines of its own at the margin and closes there; an autolink (`<https://…>`) is a link, not HTML;
  - an indented code block;
  - a fence in a block quote, on a list marker's line, or indented four columns or more;
  - a closing fence, or a line of a block, out of step with its opening fence;
  - a fence inside a comment;
  - a `<!--` that its line does not close and that is not a comment of several lines at the margin: GitHub would hide a label and not the block under it, and mdbook closes the comment itself;
  - an mdbook `\{{#…}}` directive other than `\{{#title …}}`;
  - a byte order mark, or a bare carriage return.

  Such a page is written another way: a command under a nested list item, or inside a note, is moved out of it.

**Its test** is `scripts/test-check-book-blocks.sh`, a thin entry to the Rust test `crates/mimlys/tests/book_check_fixtures.rs`, run by the same job.
It makes each page of `scripts/book-blocks-fixtures/` the one page of a small repository, runs the check on each repository of `structure/`, and prints one verdict for each fixture, each refused with its own reason and no other.
An allowed language of the check with no passing `allowed-<language>.md` fails it too, so a rule removed from the check is seen even though no page of the book breaks it.
Its last line counts the command blocks, the `both-shells` ones, the pairs and the tested blocks each kind of platform runs, and the runner's tests hold the runner to those counts on every passing fixture.

### Every command is shown working

`crates/mimlys/tests/book_guard.rs` walks `Cli::command()` (clap's grammar, the one the binary parses with, in the hidden library module `mimlys::cli`), collects every leaf command (clap's `help` apart), and fails, naming the command and what is missing, for each that has no `tested` block on both families: a `both-shells` block, or a `sh` block and a `powershell` block.
A block runs a command when one of its lines calls `mimlys` as a word (also inside `$(…)`, and after `&`) with the command's words after any global option; which options are global, and which take a value, are read from the grammar.
A `unix-only` block is not a block for Windows.

No command is excepted: `init` is shown by a block marked `tested=model`, which counts as `tested` for the guard.
A new command without an example cannot land.
The guard also fails when a command's row in the table of [the command line](../reference/cli.md) has no link to a heading of a page that holds such a block.

Two more tests read the pages themselves: the address that `install.md` gives for the interpreter's file is the pin's (`PINNED` in `mimlys-exec`'s `interpreters`), and a `grant ... tool <name>` of a page adds a tool that the profile of the task made last before it does not already hold (as `Policy::shipped` has it).

### The runner

The runner is a test of `crates/mimlys`, `tests/book_blocks.rs`.
It runs the `tested` blocks, page by page, in order:

- **Where:** `sh` blocks on Linux and macOS (`sh -e`), and `powershell` blocks on Windows (`powershell -NoProfile`, `$ErrorActionPreference = 'Stop'`).
  A `both-shells` block runs in both: with `sh -e` on Linux and macOS, and as a `powershell` block on Windows.
- **In what world:** one world and one shell for each page, as a person types the blocks into one terminal: an id a block made is there for the next, and a variable that one block sets is there in the next (`task=$(…)` once, then `$task`).
  The world has a home and a data directory of its own, the built `mimlys` and `mimlys-worker` first on `PATH`, and nothing of the runner's environment.
- **The world holds one file more** when the run has it: the JavaScript interpreter this release pins (`MIMLYS_QJS_WASM`, fetched by the job and checked against the pin of the build), copied under the name the page gives it, for the example of `interpreters install --from`.
  A run without the file fails that page, never passes it.
- **What passes:** a block that exits 0.
- **What fails:** a block that does not, or that needs something the world lacks.
  The failure names the page, the block's number and line, its text and what it printed.
- **The output** is one line for each block, with its page and position.

The examples of output on those pages (`text` blocks after a command) are copied from what the tested block prints; a block whose output differs on each run (ids, times) shows it with `…` where it differs.

### The jobs and their skips

- **`book-blocks-run`** (Linux, Windows and macOS; every push to `main` and every pull request) runs `cargo test -p mimlys --all-features --test book_blocks -- --nocapture --test-threads=1 --skip model_job_`, after fetching the interpreter's file once (checked against the pin, cached by its hash).
- The test that runs every page, `req_eng_009_the_tested_blocks_of_every_page_run`, runs once for each platform, in this job alone.
  Every other `cargo test` line of `ci.yml` skips it by name (`-- --skip`, libtest's own, so that no line is added to the skip counts): the `check` job's workspace run, its served run and its other steps, `rosetta`, `msrv`, and the lines that name a test file.
  The tests that need a model are skipped by name too (`--skip model_job_`), on those lines and on this job's.
  The runner's other tests (the fixtures, one shell for a page, the PowerShell script, the world) stay tests of the crate.
- **A test holds the workflow to that:** `req_eng_009_the_page_runner_runs_in_its_own_job_only`.
  Every `cargo test` line outside `book-blocks-run` carries the skip, so a job added later cannot run the pages without the test saying so; `book-blocks-run` skips nothing but the model tests; the model job skips nothing and holds one line for each `model_job_…` test of the crate, so no job reports a test that needs a model passed without an engine, and none goes unrun.
- The runner is not served by a daemon in any case: it starts `sh`, not `mimlys`.
- **Must not:** both jobs read the Rust cache of the `check` job of their platform and write none; `book-blocks` has `contents: read` and builds the check as a test target.

## The sign-off

**Holds:** REQ-ENG-010.
A contribution is under the Developer Certificate of Origin, each commit signed off by its author, with a linear history.

- **A vulnerability** is reported through GitHub's private vulnerability reporting, and nowhere else (`SECURITY.md`).
  No project file gives a personal address; GitHub's no-reply address of a commit's author is not personal in this sense.
- **A contribution** is accepted under the Developer Certificate of Origin 1.1, with no CLA, Apache-2.0 inbound and outbound (`CONTRIBUTING.md`).
- **The issue forms** are a bug, a feature and a question; blank issues are off.
  A bug asks for `mimlys --version`, the platform and `mimlys status --json`.
  Each form, and the chooser, points a vulnerability to private reporting.

### The job `dco`

- **Runs:** on a pull request only, Linux, with `contents: read` alone, on a checkout of the whole history (`fetch-depth: 0`, no stored credentials).
- **Checks:** `scripts/check-dco.sh <base> <head>` over the pull request's own commits, its base commit to its head commit, given through `env` (not the merge commit GitHub checks out).
  Every commit has a `Signed-off-by:` trailer, in the trailer block, that is `<author name> <author email>` as the commit records its author: the whole line, with no mailmap and no case folding, and none is a merge commit.
  A shallow checkout, a base or head that is not there, a range that cannot be listed, and an empty range are refused, so nothing passes unchecked.
- **Must not:** repeat what a contributor wrote.
  Its output names a commit by its id and a reason, never by its subject, author or address.
- **Its test:** `scripts/test-check-dco.sh` makes commits in a temporary repository with identities of its own (no configuration of the machine is read, nothing is signed with a key) and shows each verdict with its reason.
  Among the refusals are a sign-off that only comes near the author's line: a longer name that ends with the author's, words after the line, a part of it, the name or the address in another case, equality only when the author is read as a pattern, the name a `.mailmap` gives, and a continued trailer.
  `--mutants` removes each of four checks in turn (the author, the merge commit, the empty range, the shallow checkout) and weakens the comparison five ways (no whole line required, case ignored, the author read as a pattern, taken through the mailmap, the trailer not unfolded), and every verdict set must fail.
  The test is also a test of the `mimlys` crate (`tests/dco_rule.rs`, Unix), so it runs on a push too.
- **A limit:** the script is the one in the pull request's own tree; a change to it, or to the workflow, is seen in review, not by the job.

## The model jobs

A real engine serves a small model on the CI runner's CPU, and mimlys drives it with native tool calls (`decision_transport` resolved to `tool_calls`), on Linux, macOS and Windows, with two engines on each: llama.cpp (`llama-server`) and Ollama.
The reason is [RFC 019](https://github.com/nabbisen/mimlys/blob/main/rfcs/done/019-the-contract-kept.md), decision 6.
The repair itself is not asked of the small model: a 7B-class model's repair is the evidence of the [measurement of a local model](./m4-report.md).

### What they show

- **End to end** means: the measured task (the goal, scope and completion check of `tests/m4_demo.rs`) reaches a terminal state, or waits for the user, with no runtime error, and its decisions were native tool calls, read from the `decision.received` events.
  Whether the completion is `verified` is reported, never required.
- **The book's `tested=model` blocks** run in the same job, by the page runner's rules (one world and one shell per page), with the engine at its usual address.
  Among them, on both families, `init`, `model probe`, `status` and the first task of `getting-started.md`.
  A page holds no word about the job's world: a block is what a person types.
  They run in the `llama-server` rows only, because the pages' blocks name `llama-server` (`mimlys init --engine llama-server --yes`); the Ollama rows hold the end-to-end test alone.

### What they download, and how

- **Pinned by SHA-256:** each engine's release archive for each platform, and the model file.
  One GGUF file serves both engines: Ollama is given that file (a `Modelfile` that names it), never a model from its registry, so one hash pins the model on both.
- **The pins live in one file, `scripts/model-job-pins.txt`:** each download's address, size and SHA-256, and the model's licence and revision (`meta` lines).
  `scripts/model-pins.sh` reads it and downloads, and **checks the hash before anything is extracted or run**; a mismatch fails the job and runs nothing.
- **The downloads are cached by hash, within the repository's cache.**
  A cache entry is used only after its size and hash are read again.
  The repository has one cache of 10 GB for every job, and an entry that pushes it over evicts the others, the Rust caches of every job first.
  So:
  - **the model is cached once,** one entry shared by every platform and engine, keyed by its hash;
  - **an engine's archive is cached only when it is small** (llama.cpp's).
    Ollama's archives (up to 1.8 GB, mostly GPU libraries) are downloaded from their release on each run, and checked as every download is;
  - **a download resumes, and a stalled one ends:** a retry continues the part already received (`curl -C -` on the `.part`, a bounded number of attempts), a transfer under 100 KB/s for a minute is ended and retried, and the whole file is checked when it is complete.
- **The job holds no secret:** `permissions: contents: read`, no `secrets.*`, the checkout keeps no token, and nothing sends one with a download.

### What fails, and what never skips

- Inside a model job, a missing engine or model fails the job; it is never a skip.
- **The tests that need a model run in the model jobs only.**
  Every other job skips them by name, as the page runner is skipped (see [The jobs and their skips](#the-jobs-and-their-skips)).
  The same rule test holds both: no job runs them by accident, and no job reports them passed without an engine.

### The job `model-pins`

- **Runs:** Linux, on every push to `main` and every pull request, with `contents: read` and no stored credentials.
  The first steps of the model job run the same test on Linux and macOS before they download the model and the engines (not on Windows: its `curl` reads `file://` addresses another way than the test writes them).
- **Checks:** `scripts/test-model-pins.sh`.
  `scripts/model-pins.sh` downloads to a temporary name, checks the size and the SHA-256, and only then moves the file into place or unpacks it.
  A mismatch exits 1, says both hashes and leaves nothing (no `.part`, no file in place); a file already in place is read again and used only if it matches; an archive whose hash does not match is not unpacked; a pins file that cannot be read (a SHA-256 that is not 64 hexadecimal digits, an address that is not `https`, an id given twice, a line of another kind) is refused with exit 2.
  The test also reads the repository's own pins file: every download the jobs need is there, the model's licence is `Apache-2.0` or `MIT`, and its revision is a commit.
- **Must not:** reach the network (the test's "downloads" are `file://` addresses of files it makes) or send anything with a request.
- **Holds:** what CI downloads and runs for a model is pinned by hash, and checked before anything runs.

### The job `model-job`

- **Runs:** Linux, Windows and macOS, one row for each platform and engine (six rows), on every push to `main` and every pull request, so that each engine's result stands alone and a row that cannot finish in its time can be cut without hiding the other engine's result.
- **Checks:** `scripts/model-engine.sh start <engine>` unpacks the pinned engine and starts it in the background at its usual address, and waits for it to answer within a bound (ten minutes for the load of the model); if it does not answer, the job fails with the engine's log.
  - `llama-server` listens on `127.0.0.1:8080` with `--jinja`, one slot, on the CPU (`-ngl 0`), the model listed as `small`.
  - Ollama listens on `127.0.0.1:11434`, with its model made from the pinned GGUF file by a `Modelfile` and never pulled, on the CPU (`num_gpu 0`).

  Then `cargo test … --test m4_demo model_job_the_m4_task_ends_end_to_end_with_native_tool_calls`, and, in the `llama-server` rows, `--test book_blocks model_job_the_model_blocks_of_every_page_run`.
  The engine's log is printed, and the engine is stopped at the end, whatever happened.
- **Must not:** hold a secret or a token (`permissions: contents: read`, no `secrets.*`); pull a model from a registry; trust a cache entry without reading its hash again.
  The Rust cache is the `check` job's of the platform, read and not written.
- **Holds:** a real engine, a real small model and native tool calls, on all three platforms; the pages' first hour has run in CI.
