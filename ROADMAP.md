# mimlys — Roadmap

**Status:** the latest release is 0.17.1 (2026-12-31). No release is scoped.

## 1.0.0: not planned

1.0.0 is released only on the owner's explicit confirmation of 1.0.0 itself, asked as its own question. Until then every release is a 0.x minor or a patch. A change to a part the [contract](./docs/src/maintainers/contract.md) covers comes only in a minor release, announced in the [CHANGELOG](./CHANGELOG.md).

## Candidates, not scheduled

Each is a candidate only: none has a release, and each waits for the reason beside it.

- **toml with TOML 1.1.** It would change what the configuration file accepts, so it waits for a release that may change that, as its own decision.
- **similar 3.** Only if the diffs it writes stay byte for byte what they are.
- **Wasmtime 60.** The engine is pinned on Wasmtime's long-term-support line (48); 60 is due 2027-08; the move comes within 60's first year, before 48's support ends (2028-08).
- **Adaptive effort, part two.** The automatic level, parallel attempts and escalation need their own RFC; part one (effort levels, a backend per level, the fitness probe, plan-first) is released.
- **Host paths under grants** (DR-016, DR-017). They need their own RFC.
- **The limit of one running task per runtime made configurable** ([LIM-X1](./docs/src/maintainers/limits-and-defaults.md)). It is an addition, with its own RFC.
- **`cargo` inside a Windows AppContainer.** No remedy exists: the confinement hides the `NUL` device that `cargo` needs.

## Not planned

Authenticated sessions beyond the operating system's user; multi-user; plan nodes with dependencies or parallel steps; an MCP server surface; a built-in network adapter; model-based summarization; a GUI and additional languages; compiled-language adapters; remote access; vector memory; cryptographic audit integrity; policy simulation; metrics export; Windows aarch64 (see the requirements, §25).

## How a release is made

1. **Architect:** an RFC, accepted by the owner, then a handoff that cites the requirement ids and the external design's sections, with its acceptance checks and expected tests.
2. **Dev team:** implements and tests from the handoff, and returns a review request whose entry point cites the RFC, the specifications and the handoff.
3. **Architect:** reviews, with a risk rating per dimension and a Go or No-Go; a design defect goes back to the RFC first, then to the handoff.
4. **Owner:** authorizes the release. The CHANGELOG, this roadmap's table and a row of [Threat reviews](./docs/src/maintainers/threat-reviews.md) are updated.

How a release is cut, signed, published and checked is in [Landing and releasing](./docs/src/maintainers/releasing.md#how-a-release-is-cut).

RFCs enter `rfcs/proposed/`, move to `rfcs/accepted/` on the owner's sign-off, and to `rfcs/done/` when the release that ships them is tagged ([RFC 000](./rfcs/done/000-rfc-lifecycle-policy.md); the index is [rfcs/README.md](./rfcs/README.md)).

## The releases so far

Each version links to its GitHub release; the CHANGELOG says what each changed.

| Version | Date | What it brought | RFC |
|---|---|---|---|
| [0.17.1](https://github.com/nabbisen/mimlys/releases/tag/0.17.1) | 2026-12-31 | A missing worker named; two messages and the packages corrected; the book made true to the code | 021 |
| [0.17.0](https://github.com/nabbisen/mimlys/releases/tag/0.17.0) | 2026-12-29 | The dependencies at their current major versions; one rule for a panic of mimlys's own; a resumed task held to the tool definitions it pinned | 020 |
| [0.16.0](https://github.com/nabbisen/mimlys/releases/tag/0.16.0) | 2026-12-26 | The contract written and frozen; one write per transition; every command with a tested example; a real model on CI on three platforms | 019 |
| [0.15.0](https://github.com/nabbisen/mimlys/releases/tag/0.15.0) | 2026-12-14 | The first hour: true messages, `mimlys demo`, `mimlys init`, ready-made binaries, the published book | 018 |
| [0.14.0](https://github.com/nabbisen/mimlys/releases/tag/0.14.0) | 2026-11-30 | The local daemon, opt-in | 014 |
| [0.13.0](https://github.com/nabbisen/mimlys/releases/tag/0.13.0) | 2026-11-26 | Adaptive effort, part one: effort levels, several backends, the fitness probe, plan-first | 015 |
| [0.12.0](https://github.com/nabbisen/mimlys/releases/tag/0.12.0) | 2026-11-21 | The whole of what a tool printed, kept and shown (`task output`); operation of several runtimes on one machine | 013 (part two) |
| [0.11.1](https://github.com/nabbisen/mimlys/releases/tag/0.11.1) | 2026-11-21 | The WebAssembly engine's security update | — |
| [0.11.0](https://github.com/nabbisen/mimlys/releases/tag/0.11.0) | 2026-11-18 | The remainder of the independent audit, including the two residuals on Windows and macOS | — |
| [0.10.0](https://github.com/nabbisen/mimlys/releases/tag/0.10.0) | 2026-11-15 | The independent audit's fixes; the read-only open of the store, the storage view, `task prune`; the first formal proof | 013 (part one), 016, 017 |
| [0.9.0](https://github.com/nabbisen/mimlys/releases/tag/0.9.0) | 2026-11-10 | Decisions as the engine's native tool calls; one local model measured to finish the task | 012 |
| [0.8.0](https://github.com/nabbisen/mimlys/releases/tag/0.8.0) | 2026-11-08 | The macOS confinement backend, completing confinement on three platforms | 011 |
| [0.7.1](https://github.com/nabbisen/mimlys/releases/tag/0.7.1) | 2026-11-04 | The Linux backend hardened; the first release on crates.io | 011 (Amendment 1) |
| [0.7.0](https://github.com/nabbisen/mimlys/releases/tag/0.7.0) | 2026-11-03 | The first tagged release (not published to crates.io): the core, the sandbox, snapshots, the model adapter, MCP, host tools on Linux and Windows | 001 to 011 |
