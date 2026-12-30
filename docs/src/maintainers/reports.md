# Reports

These are records of measurements and reviews, each dated, and none is kept up to date.
What holds today is written in the reference ([Command line](../reference/cli.md), [Configuration](../reference/configuration.md), [Host tools](../reference/host-tools.md)) and in the design pages ([Requirements](./requirements.md), [External design](./external-design.md), [Limits and defaults](./limits-and-defaults.md), [Threat register](./threat-register.md)).

Newest first:

| Report | Measured | Release | What it measured |
|---|---|---|---|
| [M4 report](./m4-report.md) | 2026-10-29 to 2026-12-20 | 0.9.0 for run B; 0.16.0 for the model job | The context budget, compression and prefix reuse on a mock engine and on a 7B model, which fixed LIM-C1; the choice of the small model that the model job runs |
| [M8 report](./m8-report.md) | 2026-11-25 | 0.12.0 (§§1 to 8), 0.13.0 (§9) | The effort levels, the cost of a swap between a smaller and a larger model, and the fitness probe's two bounds (LIM-E2 to LIM-E5) |
| [M7b report](./m7b-report.md) | 2026-11-19 | 0.12.0 | How many executions of one user may run at once (LIM-X5), the CPU share of a host tool's tree (LIM-H7), and the cost of a task switch |
| [M6c report](./m6c-report.md) | 2026-11-07 to 2026-11-08 | 0.8.0 | The macOS backend on a CI runner: the Seatbelt profile, the clause table, the clause tests and the cache of `xcrun` |
| [M6b report](./m6b-report.md) | 2026-11-03 | 0.7.0 | The Windows backend on a CI runner: the clause table, the clause tests and the platform facts found |
| [M6a report](./m6a-report.md) | 2026-10-29 to 2026-11-04 | 0.7.0, 0.7.1 | The Linux backend on the reference machine: the clause table, the clause tests and the hardening of 0.7.1 |

[Baseline and milestones](./milestones.md) is the record of the baseline and of what each milestone met.

There is no M2 report in the repository: the review of milestone M2 was kept outside it.
Its two figures, measured in 2026-10 in the development of 0.7.0, are that the setup of an execution takes under a millisecond in steady state (LIM-S8), and that a worker's base is 177 MiB in a release build, the compiled interpreter included (REQ-SCHED-003).
